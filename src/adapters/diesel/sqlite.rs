//! SQLite adapter built on Diesel Async.
//!
//! Diesel Async drives SQLite through a wrapper that runs the synchronous
//! driver on a blocking thread. This module implements the Unidatabase traits
//! on the pool, the pooled connection and the raw connection, so any of them
//! can be passed to code that is generic over capabilities.
//!
//! # Examples
//!
//! Create an in-memory database, run setup SQL and use a transaction:
//!
//! ```no_run
//! use unidatabase::{Transactionable, capabilities::RawExecutable};
//! use unidatabase::adapters::diesel::{DieselSqliteError, in_memory_sqlite_pool};
//!
//! # async fn demo() -> Result<(), DieselSqliteError> {
//! let mut pool = in_memory_sqlite_pool().await?;
//! pool.execute_raw("CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT)").await?;
//!
//! pool.transaction(|tx| {
//!     Box::pin(async move {
//!         tx.execute_raw("INSERT INTO notes (body) VALUES ('a')").await?;
//!         tx.execute_raw("INSERT INTO notes (body) VALUES ('b')").await?;
//!         Ok::<_, DieselSqliteError>(())
//!     })
//! })
//! .await?;
//! # Ok(())
//! # }
//! ```

use async_trait::async_trait;
use diesel::{
    deserialize::{self, FromSql},
    sql_query,
    sql_types::{BigInt, Binary, Bool, Double, Nullable, Text},
    sqlite::{Sqlite, SqliteConnection, SqliteType, SqliteValue},
};
use diesel_async::{
    AsyncConnection, RunQueryDsl,
    pooled_connection::{
        AsyncDieselConnectionManager,
        deadpool::{Object as DieselObject, Pool as DieselPool},
    },
    sync_connection_wrapper::SyncConnectionWrapper,
};
use diesel_dynamic_schema::dynamic_value::{Any, DynamicRow as DieselDynamicRow, NamedField};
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

/// Errors returned by the Diesel SQLite adapter.
///
/// Use [`kind`](Self::kind) to get a backend-neutral [`ErrorKind`].
#[derive(Debug, thiserror::Error)]
pub enum DieselSqliteError {
    /// The pool could not be built or a connection could not be acquired.
    #[error("Diesel pool error: {0}")]
    Pool(String),
    /// An error from Diesel while running or decoding a query.
    #[error("Diesel query error: {0}")]
    Query(#[from] diesel::result::Error),
    /// Uniquery could not compile the operation node into SQL.
    #[error("Uniquery compilation error: {0}")]
    Compile(#[from] uniquery::compiler::CompileError),
    /// A value, parameter or statement shape SQLite or this adapter does not
    /// support (for example `RETURNING`, arrays or out-of-range integers).
    #[error("unsupported SQLite parameter: {0}")]
    UnsupportedValue(String),
}

impl DieselSqliteError {
    /// Maps this error onto a backend-neutral [`ErrorKind`].
    ///
    /// # Examples
    ///
    /// ```
    /// use unidatabase::ErrorKind;
    /// use unidatabase::adapters::diesel::DieselSqliteError;
    ///
    /// assert_eq!(DieselSqliteError::Pool("closed".into()).kind(), ErrorKind::Connection);
    /// assert_eq!(
    ///     DieselSqliteError::UnsupportedValue("arrays".into()).kind(),
    ///     ErrorKind::Unsupported,
    /// );
    /// ```
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Pool(_) => ErrorKind::Connection,
            Self::Query(diesel::result::Error::DeserializationError(_)) => ErrorKind::Decode,
            Self::Query(diesel::result::Error::SerializationError(_)) => ErrorKind::Bind,
            Self::Query(_) => ErrorKind::Execute,
            Self::Compile(_) => ErrorKind::Compile,
            Self::UnsupportedValue(_) => ErrorKind::Unsupported,
        }
    }
}

impl AdapterError for DieselSqliteError {
    fn unsupported(message: impl Into<String>) -> Self {
        Self::UnsupportedValue(message.into())
    }
}

// -------------------- Backend Type Aliases & Constructors --------------------

/// Diesel Async's SQLite wrapper runs synchronous SQLite work on a blocking
/// thread. This is the backend's native connection type for this adapter.
pub type DieselSqliteRawConnection = SyncConnectionWrapper<SqliteConnection>;
/// The pool of [`DieselSqliteRawConnection`]s (a `deadpool` pool).
pub type DieselSqlitePool = DieselPool<DieselSqliteRawConnection>;
/// A connection checked out of a [`DieselSqlitePool`]; returned to the pool
/// when dropped.
pub type DieselSqliteConnection = DieselObject<DieselSqliteRawConnection>;

type RawDynamicRow = DieselDynamicRow<NamedField<Option<DatabaseValue>>>;

/// Builds a Diesel Async SQLite pool for `url`, holding at most
/// `max_connections` connections.
///
/// Connections are opened lazily, so a bad `url` surfaces when the first
/// connection is acquired rather than here.
///
/// # Examples
///
/// ```no_run
/// use unidatabase::Poolable;
/// use unidatabase::adapters::diesel::{DieselSqliteError, connect_sqlite_pool};
///
/// # async fn demo() -> Result<(), DieselSqliteError> {
/// let pool = connect_sqlite_pool("app.db", 5).await?;
/// let _connection = pool.acquire().await?;
/// # Ok(())
/// # }
/// ```
pub async fn connect_sqlite_pool(
    url: &str,
    max_connections: usize,
) -> Result<DieselSqlitePool, DieselSqliteError> {
    let manager = AsyncDieselConnectionManager::<DieselSqliteRawConnection>::new(url);
    DieselPool::builder(manager)
        .max_size(max_connections)
        .build()
        .map_err(|error| DieselSqliteError::Pool(error.to_string()))
}

/// Creates a single-connection in-memory SQLite pool.
///
/// # Examples
///
/// ```no_run
/// use unidatabase::capabilities::RawExecutable;
/// use unidatabase::adapters::diesel::{DieselSqliteError, in_memory_sqlite_pool};
///
/// # async fn demo() -> Result<(), DieselSqliteError> {
/// let mut pool = in_memory_sqlite_pool().await?;
/// pool.execute_raw("CREATE TABLE t (id INTEGER)").await?;
/// # Ok(())
/// # }
/// ```
pub async fn in_memory_sqlite_pool() -> Result<DieselSqlitePool, DieselSqliteError> {
    connect_sqlite_pool(":memory:", 1).await
}

// -------------------- Pool Acquisition --------------------

#[async_trait]
impl Poolable for DieselSqlitePool {
    type Connection = DieselSqliteConnection;
    type Error = DieselSqliteError;

    async fn acquire(&self) -> Result<Self::Connection, Self::Error> {
        self.get()
            .await
            .map_err(|error| DieselSqliteError::Pool(error.to_string()))
    }
}

// -------------------- Raw SQL --------------------

#[async_trait]
impl RawExecutable for DieselSqlitePool {
    type Error = DieselSqliteError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        let mut connection = self
            .get()
            .await
            .map_err(|error| DieselSqliteError::Pool(error.to_string()))?;
        Ok(sql_query(sql).execute(&mut *connection).await? as u64)
    }
}

#[async_trait]
impl RawExecutable for DieselSqliteConnection {
    type Error = DieselSqliteError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        Ok(sql_query(sql).execute(&mut **self).await? as u64)
    }
}

#[async_trait]
impl RawExecutable for DieselSqliteRawConnection {
    type Error = DieselSqliteError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        Ok(sql_query(sql).execute(self).await? as u64)
    }
}

// -------------------- Parameter Binding --------------------

// `BoxedSqlQuery` keeps its Rust type stable while parameters are appended in
// a runtime loop. Values are bound, never interpolated into SQL.
macro_rules! bind_params {
    ($sql:expr, $params:expr) => {{
        let mut query = sql_query($sql).into_boxed::<Sqlite>();
        for param in $params {
            query = match param {
                SqliteParam::Null => query.bind::<Nullable<Text>, _>(None::<String>),
                SqliteParam::Bool(v) => query.bind::<Bool, _>(v),
                SqliteParam::Int(v) => query.bind::<BigInt, _>(v),
                SqliteParam::Float(v) => query.bind::<Double, _>(v),
                SqliteParam::String(v) => query.bind::<Text, _>(v),
                SqliteParam::Bytes(v) => query.bind::<Binary, _>(v),
            };
        }
        query
    }};
}

/// Converts a Diesel dynamic row into a [`DynamicRow`].
fn map_row(row: RawDynamicRow) -> DynamicRow {
    let mut columns = Vec::with_capacity(row.len());
    let mut values = Vec::with_capacity(row.len());
    for field in &row {
        columns.push(ColumnInfo {
            name: field.name.clone(),
            type_name: None,
            nullable: None,
        });
        values.push(field.value.clone().unwrap_or(DatabaseValue::Null));
    }
    DynamicRow::new(columns, values)
}

async fn search_on(
    connection: &mut DieselSqliteRawConnection,
    node: SelectQueryNode,
) -> Result<Vec<DynamicRow>, DieselSqliteError> {
    let compiled = compile_sqlite::<DieselSqliteError>(node)?;
    let params = sqlite_params::<DieselSqliteError>(compiled.parameters)?;
    let rows: Vec<RawDynamicRow> = bind_params!(compiled.sql, params).load(connection).await?;
    Ok(rows.into_iter().map(map_row).collect())
}

async fn execute_on(
    connection: &mut DieselSqliteRawConnection,
    node: OperationNode,
    want_insert_id: bool,
) -> Result<ExecOutcome, DieselSqliteError> {
    let compiled = compile_sqlite::<DieselSqliteError>(node)?;
    let params = sqlite_params::<DieselSqliteError>(compiled.parameters)?;
    let rows_affected = bind_params!(compiled.sql, params)
        .execute(connection)
        .await? as u64;

    let mut last_insert_id = None;
    if want_insert_id && rows_affected > 0 {
        let row: RawDynamicRow = sql_query("SELECT last_insert_rowid() AS id")
            .get_result(connection)
            .await?;
        for field in &row {
            if let Some(DatabaseValue::Int(id)) = &field.value {
                last_insert_id = Some(*id);
                break;
            }
        }
    }

    Ok(ExecOutcome {
        rows_affected,
        last_insert_id,
    })
}

// -------------------- Runners & Capabilities --------------------

#[async_trait]
impl SqliteRunner for DieselSqliteRawConnection {
    type Error = DieselSqliteError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        search_on(self, node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        execute_on(self, node, want_insert_id).await
    }
}

#[async_trait]
impl SqliteRunner for DieselSqliteConnection {
    type Error = DieselSqliteError;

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
impl SqliteRunner for DieselSqlitePool {
    type Error = DieselSqliteError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        let mut connection = self
            .get()
            .await
            .map_err(|error| DieselSqliteError::Pool(error.to_string()))?;
        search_on(&mut *connection, node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        let mut connection = self
            .get()
            .await
            .map_err(|error| DieselSqliteError::Pool(error.to_string()))?;
        execute_on(&mut *connection, node, want_insert_id).await
    }
}

impl_sqlite_capabilities!(DieselSqlitePool, DieselSqliteError);
impl_sqlite_capabilities!(DieselSqliteConnection, DieselSqliteError);
impl_sqlite_capabilities!(DieselSqliteRawConnection, DieselSqliteError);

// -------------------- Transaction Lifecycle --------------------

#[async_trait]
impl Transactionable for DieselSqlitePool {
    type Error = DieselSqliteError;
    type Transaction = DieselSqliteRawConnection;

    async fn transaction<T, F>(&mut self, callback: F) -> Result<T, Self::Error>
    where
        T: Send,
        F: Send
            + for<'a> FnOnce(&'a mut Self::Transaction) -> TransactionFuture<'a, T, Self::Error>,
    {
        let mut connection = self
            .get()
            .await
            .map_err(|error| DieselSqliteError::Pool(error.to_string()))?;

        (&mut *connection)
            .transaction(async move |raw| callback(raw).await)
            .await
    }
}

// -------------------- Dynamic Value Deserialization --------------------

// Diesel's Any marker allows one runtime-selected FromSql implementation to
// decode SQLite's dynamically typed result columns.
impl FromSql<Any, Sqlite> for DatabaseValue {
    fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        match value.value_type() {
            Some(SqliteType::Text) => {
                <String as FromSql<Text, Sqlite>>::from_sql(value).map(DatabaseValue::String)
            }
            Some(SqliteType::Binary) => {
                <Vec<u8> as FromSql<Binary, Sqlite>>::from_sql(value).map(DatabaseValue::Bytes)
            }
            // SQLite stores reals as 64-bit doubles; reading through f32 would lose precision.
            Some(SqliteType::Float | SqliteType::Double) => {
                <f64 as FromSql<Double, Sqlite>>::from_sql(value).map(DatabaseValue::Float)
            }
            Some(SqliteType::SmallInt) => {
                <i16 as FromSql<diesel::sql_types::SmallInt, Sqlite>>::from_sql(value)
                    .map(|value| DatabaseValue::Int(value as i64))
            }
            Some(SqliteType::Integer) => {
                <i32 as FromSql<diesel::sql_types::Integer, Sqlite>>::from_sql(value)
                    .map(|value| DatabaseValue::Int(value as i64))
            }
            Some(SqliteType::Long) => {
                <i64 as FromSql<BigInt, Sqlite>>::from_sql(value).map(DatabaseValue::Int)
            }
            None => Err("SQLite returned a NULL value through the non-null decoder".into()),
        }
    }
}
