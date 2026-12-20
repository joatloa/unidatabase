//! SQLite adapter built on SQLx.
//!
//! The pool, pooled connection and transaction types are SQLx's own; this
//! module implements the Unidatabase traits directly on them, so any of the
//! three can be passed to code that is generic over capabilities.
//!
//! # Examples
//!
//! Create an in-memory database, run setup SQL and use a transaction:
//!
//! ```no_run
//! use unidatabase::{Transactionable, capabilities::RawExecutable};
//! use unidatabase::adapters::sqlx::{SqlxSqliteError, in_memory_sqlite_pool};
//!
//! # async fn demo() -> Result<(), SqlxSqliteError> {
//! let mut pool = in_memory_sqlite_pool().await?;
//! pool.execute_raw("CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT)").await?;
//!
//! pool.transaction(|tx| {
//!     Box::pin(async move {
//!         tx.execute_raw("INSERT INTO notes (body) VALUES ('a')").await?;
//!         tx.execute_raw("INSERT INTO notes (body) VALUES ('b')").await?;
//!         Ok::<_, SqlxSqliteError>(())
//!     })
//! })
//! .await?;
//! # Ok(())
//! # }
//! ```

use async_trait::async_trait;
use sqlx::{
    Column, Row, Transaction, TypeInfo, ValueRef,
    pool::PoolConnection,
    sqlite::{Sqlite, SqliteConnection, SqlitePool, SqlitePoolOptions, SqliteRow},
};
use uniquery::node::{OperationNode, query::SelectQueryNode};

use super::super::common::{
    AdapterError, ExecOutcome, SqliteParam, SqliteRunner, compile_sqlite, impl_sqlite_capabilities,
    sqlite_params,
};
use crate::{
    ErrorKind, Poolable, Transactionable,
    capabilities::RawExecutable,
    contexts::TransactionFuture,
    data::{ColumnInfo, DatabaseValue, DynamicRow},
};

// -------------------- Errors --------------------

/// Errors returned by the SQLx SQLite adapter.
///
/// Use [`kind`](Self::kind) to get a backend-neutral [`ErrorKind`].
#[derive(Debug, thiserror::Error)]
pub enum SqlxSqliteError {
    /// An error from SQLx itself (connection, execution or decoding).
    #[error("SQLx error: {0}")]
    Sqlx(#[from] sqlx::Error),
    /// Uniquery could not compile the operation node into SQL.
    #[error("Uniquery compilation error: {0}")]
    Compile(#[from] uniquery::compiler::CompileError),
    /// A value, parameter or statement shape SQLite or this adapter does not
    /// support (for example `RETURNING`, arrays or out-of-range integers).
    #[error("unsupported SQLite parameter: {0}")]
    UnsupportedValue(String),
}

impl SqlxSqliteError {
    /// Maps this error onto a backend-neutral [`ErrorKind`].
    ///
    /// # Examples
    ///
    /// ```
    /// use unidatabase::ErrorKind;
    /// use unidatabase::adapters::sqlx::SqlxSqliteError;
    ///
    /// let error = SqlxSqliteError::Sqlx(sqlx::Error::PoolTimedOut);
    /// assert_eq!(error.kind(), ErrorKind::Connection);
    ///
    /// let error = SqlxSqliteError::UnsupportedValue("arrays".into());
    /// assert_eq!(error.kind(), ErrorKind::Unsupported);
    /// ```
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Sqlx(error) => match error {
                sqlx::Error::Configuration(_)
                | sqlx::Error::Io(_)
                | sqlx::Error::Tls(_)
                | sqlx::Error::PoolTimedOut
                | sqlx::Error::PoolClosed
                | sqlx::Error::WorkerCrashed => ErrorKind::Connection,
                sqlx::Error::Encode(_) => ErrorKind::Bind,
                sqlx::Error::Decode(_)
                | sqlx::Error::ColumnDecode { .. }
                | sqlx::Error::ColumnNotFound(_)
                | sqlx::Error::ColumnIndexOutOfBounds { .. }
                | sqlx::Error::TypeNotFound { .. } => ErrorKind::Decode,
                _ => ErrorKind::Execute,
            },
            Self::Compile(_) => ErrorKind::Compile,
            Self::UnsupportedValue(_) => ErrorKind::Unsupported,
        }
    }
}

impl AdapterError for SqlxSqliteError {
    fn unsupported(message: impl Into<String>) -> Self {
        Self::UnsupportedValue(message.into())
    }
}

// -------------------- Backend Type Aliases & Constructors --------------------

/// The backend's native pool type; no Unidatabase pool wrapper is required.
pub type SqlxSqlitePool = SqlitePool;
/// The backend's native pooled connection type.
pub type SqlxSqliteConnection = PoolConnection<Sqlite>;
/// The backend's native transaction type.
pub type SqlxSqliteTransaction<'a> = Transaction<'a, Sqlite>;

/// Creates a SQLx SQLite pool for `url`, holding at most `max_connections`
/// connections.
///
/// # Examples
///
/// Open (creating if needed) a file database, then borrow a connection:
///
/// ```no_run
/// use unidatabase::Poolable;
/// use unidatabase::adapters::sqlx::{SqlxSqliteError, connect_sqlite_pool};
///
/// # async fn demo() -> Result<(), SqlxSqliteError> {
/// let pool = connect_sqlite_pool("sqlite://app.db?mode=rwc", 5).await?;
/// let _connection = pool.acquire().await?;
/// # Ok(())
/// # }
/// ```
pub async fn connect_sqlite_pool(
    url: &str,
    max_connections: u32,
) -> Result<SqlxSqlitePool, SqlxSqliteError> {
    Ok(SqlitePoolOptions::new()
        .max_connections(max_connections)
        .connect(url)
        .await?)
}

/// Creates a single-connection in-memory database. Keeping the connection
/// alive prevents SQLite from discarding the in-memory database.
///
/// Because there is exactly one connection, the data is visible to every
/// user of the pool, but a transaction holds the only connection until it
/// finishes. Do not acquire a second connection while one is checked out.
///
/// # Examples
///
/// ```no_run
/// use unidatabase::capabilities::RawExecutable;
/// use unidatabase::adapters::sqlx::{SqlxSqliteError, in_memory_sqlite_pool};
///
/// # async fn demo() -> Result<(), SqlxSqliteError> {
/// let mut pool = in_memory_sqlite_pool().await?;
/// pool.execute_raw("CREATE TABLE t (id INTEGER)").await?;
/// // The table is still there on the next call.
/// let inserted = pool.execute_raw("INSERT INTO t VALUES (1)").await?;
/// assert_eq!(inserted, 1);
/// # Ok(())
/// # }
/// ```
pub async fn in_memory_sqlite_pool() -> Result<SqlxSqlitePool, SqlxSqliteError> {
    Ok(SqlitePoolOptions::new()
        .max_connections(1)
        .min_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await?)
}

// -------------------- Pool Acquisition --------------------

#[async_trait]
impl Poolable for SqlitePool {
    type Connection = PoolConnection<Sqlite>;
    type Error = SqlxSqliteError;

    async fn acquire(&self) -> Result<Self::Connection, Self::Error> {
        Ok(SqlitePool::acquire(self).await?)
    }
}

// -------------------- Raw SQL --------------------

#[async_trait]
impl RawExecutable for SqlitePool {
    type Error = SqlxSqliteError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        let mut connection = SqlitePool::acquire(self).await?;
        Ok(sqlx::query(sql)
            .execute(&mut *connection)
            .await?
            .rows_affected())
    }
}

#[async_trait]
impl RawExecutable for PoolConnection<Sqlite> {
    type Error = SqlxSqliteError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        Ok(sqlx::query(sql).execute(&mut **self).await?.rows_affected())
    }
}

#[async_trait]
impl RawExecutable for Transaction<'_, Sqlite> {
    type Error = SqlxSqliteError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        Ok(sqlx::query(sql).execute(&mut **self).await?.rows_affected())
    }
}

// -------------------- Row Mapping --------------------

/// Converts a SQLx row into a [`DynamicRow`], decoding by SQLite storage type.
fn map_row(row: SqliteRow) -> Result<DynamicRow, SqlxSqliteError> {
    let mut columns = Vec::with_capacity(row.len());
    let mut values = Vec::with_capacity(row.len());

    for (index, column) in row.columns().iter().enumerate() {
        columns.push(ColumnInfo {
            name: column.name().to_owned(),
            type_name: Some(column.type_info().name().to_owned()),
            nullable: None,
        });

        let raw = row.try_get_raw(index)?;
        if raw.is_null() {
            values.push(DatabaseValue::Null);
            continue;
        }

        let type_name = raw.type_info().name().to_ascii_uppercase();
        let value = match type_name.as_str() {
            "INTEGER" | "INT" | "BIGINT" => DatabaseValue::Int(row.try_get(index)?),
            "REAL" | "FLOAT" | "DOUBLE" => DatabaseValue::Float(row.try_get(index)?),
            "BLOB" => DatabaseValue::Bytes(row.try_get(index)?),
            "TEXT" | "VARCHAR" | "CHAR" | "CLOB" => DatabaseValue::String(row.try_get(index)?),
            other => {
                return Err(SqlxSqliteError::UnsupportedValue(format!(
                    "SQLite returned an unsupported storage type `{other}` for column `{}`",
                    column.name()
                )));
            }
        };
        values.push(value);
    }

    Ok(DynamicRow::new(columns, values))
}

// -------------------- Query Execution --------------------

macro_rules! bind_params {
    ($sql:expr, $params:expr) => {{
        let mut query = sqlx::query::<Sqlite>($sql);
        for param in $params {
            query = match param {
                SqliteParam::Null => query.bind(Option::<String>::None),
                SqliteParam::Bool(v) => query.bind(v),
                SqliteParam::Int(v) => query.bind(v),
                SqliteParam::Float(v) => query.bind(v),
                SqliteParam::String(v) => query.bind(v),
                SqliteParam::Bytes(v) => query.bind(v),
            };
        }
        query
    }};
}

async fn search_on(
    connection: &mut SqliteConnection,
    node: SelectQueryNode,
) -> Result<Vec<DynamicRow>, SqlxSqliteError> {
    let compiled = compile_sqlite::<SqlxSqliteError>(node)?;
    let params = sqlite_params::<SqlxSqliteError>(compiled.parameters)?;
    let rows = bind_params!(&compiled.sql, params)
        .fetch_all(connection)
        .await?;
    rows.into_iter().map(map_row).collect()
}

async fn execute_on(
    connection: &mut SqliteConnection,
    node: OperationNode,
    want_insert_id: bool,
) -> Result<ExecOutcome, SqlxSqliteError> {
    let compiled = compile_sqlite::<SqlxSqliteError>(node)?;
    let params = sqlite_params::<SqlxSqliteError>(compiled.parameters)?;
    let result = bind_params!(&compiled.sql, params)
        .execute(connection)
        .await?;
    let rows_affected = result.rows_affected();
    Ok(ExecOutcome {
        rows_affected,
        last_insert_id: (want_insert_id && rows_affected > 0).then(|| result.last_insert_rowid()),
    })
}

// -------------------- Runners & Capabilities --------------------

#[async_trait]
impl SqliteRunner for SqlitePool {
    type Error = SqlxSqliteError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        let mut connection = SqlitePool::acquire(self).await?;
        search_on(&mut connection, node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        let mut connection = SqlitePool::acquire(self).await?;
        execute_on(&mut connection, node, want_insert_id).await
    }
}

#[async_trait]
impl SqliteRunner for PoolConnection<Sqlite> {
    type Error = SqlxSqliteError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        search_on(&mut **self, node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        execute_on(&mut **self, node, want_insert_id).await
    }
}

#[async_trait]
impl SqliteRunner for Transaction<'_, Sqlite> {
    type Error = SqlxSqliteError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        search_on(&mut **self, node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        execute_on(&mut **self, node, want_insert_id).await
    }
}

impl_sqlite_capabilities!(SqlitePool, SqlxSqliteError);
impl_sqlite_capabilities!(PoolConnection<Sqlite>, SqlxSqliteError);
impl_sqlite_capabilities!(@transaction Transaction<Sqlite>, SqlxSqliteError);

// -------------------- Transaction Lifecycle --------------------

#[async_trait]
impl Transactionable for SqlitePool {
    type Error = SqlxSqliteError;
    type Transaction = Transaction<'static, Sqlite>;

    async fn transaction<T, F>(&mut self, callback: F) -> Result<T, Self::Error>
    where
        T: Send,
        F: Send
            + for<'a> FnOnce(&'a mut Self::Transaction) -> TransactionFuture<'a, T, Self::Error>,
    {
        let mut transaction = self.begin().await?;
        match callback(&mut transaction).await {
            Ok(value) => {
                transaction.commit().await?;
                Ok(value)
            }
            Err(error) => {
                let _ = transaction.rollback().await;
                Err(error)
            }
        }
    }
}
