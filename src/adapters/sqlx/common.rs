//! Shared SQLx execution, error mapping, connection and transaction support.

use async_trait::async_trait;
use sqlx::{
    Database, Encode, Executor, IntoArguments, Pool, Transaction, Type, pool::PoolConnection,
};
use uniquery::{
    compiler::{CompileError, SqlCompiler},
    node::{OperationNode, query::SelectQueryNode},
};

use crate::{
    DynamicRow, ErrorKind, Poolable, Transactionable, capabilities::RawExecutable,
    contexts::TransactionFuture,
};

use super::super::common::{
    AdapterError, AdapterRunner, DatabaseParam, ExecOutcome, compile_dialect, database_params,
};

/// Errors returned by the SQLx adapters.
#[derive(Debug, thiserror::Error)]
pub enum SqlxError {
    /// An error reported by SQLx while configuring, acquiring or using a
    /// connection.
    #[error("SQLx error: {0}")]
    Sqlx(#[from] sqlx::Error),
    /// Uniquery could not compile the operation node into SQL.
    #[error("Uniquery compilation error: {0}")]
    Compile(#[from] CompileError),
    /// An operation, statement shape or value is not supported by this adapter.
    #[error("unsupported SQLx operation: {0}")]
    UnsupportedValue(String),
}

impl SqlxError {
    /// Maps this error onto a backend-neutral [`ErrorKind`].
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

impl AdapterError for SqlxError {
    fn unsupported(message: impl Into<String>) -> Self {
        Self::UnsupportedValue(message.into())
    }
}

/// Backend-specific behavior for a SQLx database.
///
/// The async operations are required methods implemented by each backend module
/// so the generic capability and context implementations only need the
/// `SqlxBackend` bound.
#[async_trait]
pub(crate) trait SqlxBackend: Database + Sync {
    /// Uniquery dialect used to compile operations for this backend.
    type Dialect: SqlCompiler + Default;
    /// Driver value bound for SQL `NULL` parameters.
    type Null: Send + 'static;

    /// Returns the driver value bound for SQL `NULL` parameters.
    fn null() -> Self::Null;

    /// Decodes a driver row into an owned dynamic row.
    fn decode(row: Self::Row) -> Result<DynamicRow, SqlxError>;

    /// Returns the number of affected rows from a driver result.
    fn rows_affected(result: &Self::QueryResult) -> u64;

    /// Returns the generated insert identifier from a driver result, if any.
    fn last_insert_id(result: &Self::QueryResult) -> Option<i64>;

    /// Compiles and runs a `SELECT` on an acquired connection.
    async fn search_query(
        connection: &mut Self::Connection,
        node: SelectQueryNode,
    ) -> Result<Vec<DynamicRow>, SqlxError>;

    /// Compiles and runs a non-query statement on an acquired connection.
    async fn execute_query(
        connection: &mut Self::Connection,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, SqlxError>;

    /// Runs a raw SQL statement on an acquired connection.
    async fn raw_query(connection: &mut Self::Connection, sql: &str) -> Result<u64, SqlxError>;
}

/// Compiles and runs a `SELECT` through SQLx for a backend satisfying the
/// driver encoding and executor bounds.
pub(crate) async fn search_on<DB>(
    connection: &mut DB::Connection,
    node: SelectQueryNode,
) -> Result<Vec<DynamicRow>, SqlxError>
where
    DB: SqlxBackend,
    for<'c> &'c mut DB::Connection: Executor<'c, Database = DB>,
    for<'q> DB::Arguments<'q>: IntoArguments<'q, DB>,
    DB::Null: Type<DB>,
    for<'q> DB::Null: Encode<'q, DB>,
    bool: Type<DB>,
    for<'q> bool: Encode<'q, DB>,
    i64: Type<DB>,
    for<'q> i64: Encode<'q, DB>,
    f64: Type<DB>,
    for<'q> f64: Encode<'q, DB>,
    String: Type<DB>,
    for<'q> String: Encode<'q, DB>,
    Vec<u8>: Type<DB>,
    for<'q> Vec<u8>: Encode<'q, DB>,
{
    let compiled = compile_dialect::<DB::Dialect, SqlxError>(node)?;
    let params = database_params::<SqlxError>(compiled.parameters)?;
    let mut query = sqlx::query::<DB>(&compiled.sql);
    for param in params {
        query = match param {
            DatabaseParam::Null => query.bind(DB::null()),
            DatabaseParam::Bool(value) => query.bind(value),
            DatabaseParam::Int(value) => query.bind(value),
            DatabaseParam::Float(value) => query.bind(value),
            DatabaseParam::String(value) => query.bind(value),
            DatabaseParam::Bytes(value) => query.bind(value),
        };
    }
    let rows = query.fetch_all(connection).await?;
    rows.into_iter().map(DB::decode).collect()
}

/// Compiles and runs a non-query statement through SQLx for a backend
/// satisfying the driver encoding and executor bounds.
pub(crate) async fn execute_on<DB>(
    connection: &mut DB::Connection,
    node: OperationNode,
    want_insert_id: bool,
) -> Result<ExecOutcome, SqlxError>
where
    DB: SqlxBackend,
    for<'c> &'c mut DB::Connection: Executor<'c, Database = DB>,
    for<'q> DB::Arguments<'q>: IntoArguments<'q, DB>,
    DB::Null: Type<DB>,
    for<'q> DB::Null: Encode<'q, DB>,
    bool: Type<DB>,
    for<'q> bool: Encode<'q, DB>,
    i64: Type<DB>,
    for<'q> i64: Encode<'q, DB>,
    f64: Type<DB>,
    for<'q> f64: Encode<'q, DB>,
    String: Type<DB>,
    for<'q> String: Encode<'q, DB>,
    Vec<u8>: Type<DB>,
    for<'q> Vec<u8>: Encode<'q, DB>,
{
    let compiled = compile_dialect::<DB::Dialect, SqlxError>(node)?;
    let params = database_params::<SqlxError>(compiled.parameters)?;
    let mut query = sqlx::query::<DB>(&compiled.sql);
    for param in params {
        query = match param {
            DatabaseParam::Null => query.bind(DB::null()),
            DatabaseParam::Bool(value) => query.bind(value),
            DatabaseParam::Int(value) => query.bind(value),
            DatabaseParam::Float(value) => query.bind(value),
            DatabaseParam::String(value) => query.bind(value),
            DatabaseParam::Bytes(value) => query.bind(value),
        };
    }
    let result = query.execute(connection).await?;
    let rows_affected = DB::rows_affected(&result);
    Ok(ExecOutcome {
        rows_affected,
        last_insert_id: (want_insert_id && rows_affected > 0)
            .then(|| DB::last_insert_id(&result))
            .flatten(),
    })
}

/// Runs raw SQL through SQLx and returns the affected row count.
pub(crate) async fn raw_on<DB>(connection: &mut DB::Connection, sql: &str) -> Result<u64, SqlxError>
where
    DB: SqlxBackend,
    for<'c> &'c mut DB::Connection: Executor<'c, Database = DB>,
    for<'q> DB::Arguments<'q>: IntoArguments<'q, DB>,
{
    let result = sqlx::query::<DB>(sql).execute(connection).await?;
    Ok(DB::rows_affected(&result))
}

#[async_trait]
impl<DB: SqlxBackend> AdapterRunner for Pool<DB> {
    type Error = SqlxError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        let mut connection = Pool::acquire(self).await?;
        DB::search_query(&mut connection, node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        let mut connection = Pool::acquire(self).await?;
        DB::execute_query(&mut connection, node, want_insert_id).await
    }
}

#[async_trait]
impl<DB: SqlxBackend> AdapterRunner for PoolConnection<DB> {
    type Error = SqlxError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        DB::search_query(&mut **self, node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        DB::execute_query(&mut **self, node, want_insert_id).await
    }
}

#[async_trait]
impl<DB: SqlxBackend> AdapterRunner for Transaction<'_, DB> {
    type Error = SqlxError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        DB::search_query(&mut **self, node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        DB::execute_query(&mut **self, node, want_insert_id).await
    }
}

#[async_trait]
impl<DB: SqlxBackend> RawExecutable for Pool<DB> {
    type Error = SqlxError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        let mut connection = Pool::acquire(self).await?;
        DB::raw_query(&mut connection, sql).await
    }
}

#[async_trait]
impl<DB: SqlxBackend> RawExecutable for PoolConnection<DB> {
    type Error = SqlxError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        DB::raw_query(&mut **self, sql).await
    }
}

#[async_trait]
impl<DB: SqlxBackend> RawExecutable for Transaction<'_, DB> {
    type Error = SqlxError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        DB::raw_query(&mut **self, sql).await
    }
}

#[async_trait]
impl<DB: SqlxBackend> Poolable for Pool<DB> {
    type Connection = PoolConnection<DB>;
    type Error = SqlxError;

    async fn acquire(&self) -> Result<Self::Connection, Self::Error> {
        Ok(Pool::acquire(self).await?)
    }
}

#[async_trait]
impl<DB: SqlxBackend> Transactionable for Pool<DB> {
    type Error = SqlxError;
    type Transaction = Transaction<'static, DB>;

    async fn transaction<T, F>(&mut self, callback: F) -> Result<T, Self::Error>
    where
        T: Send,
        F: Send
            + for<'a> FnOnce(&'a mut Self::Transaction) -> TransactionFuture<'a, T, Self::Error>,
    {
        let mut transaction = Pool::begin(self).await?;
        match callback(&mut transaction).await {
            Ok(value) => {
                transaction.commit().await?;
                Ok(value)
            }
            Err(error) => {
                transaction.rollback().await?;
                Err(error)
            }
        }
    }
}
