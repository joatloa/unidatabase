//! Shared SQLx query execution and backend behavior.

use async_trait::async_trait;
use sqlx::{Database, Encode, Executor, IntoArguments, Type};
use uniquery::node::{OperationNode, query::SelectQueryNode};

use uniquery::compiler::SqlCompiler;

use crate::{
    Dialect, DynamicRow,
    adapters::common::{DatabaseParam, ExecOutcome, compile_dialect, database_params},
};

use super::error::SqlxError;

/// Backend-specific behavior for a SQLx database.
///
/// The async operations are required methods implemented by each backend module
/// so the generic capability and context implementations only need the
/// `SqlxBackend` bound.
#[async_trait]
pub(crate) trait SqlxBackend: Database + Sync {
    /// Uniquery dialect used to compile operations for this backend.
    type Compiler: SqlCompiler + Default;
    const DIALECT: Dialect;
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

    /// Loads identifiers from the migration tracking table.
    async fn migration_ids(connection: &mut Self::Connection) -> Result<Vec<String>, SqlxError>;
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
    let compiled = compile_dialect::<DB::Compiler, SqlxError>(node)?;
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
    let compiled = compile_dialect::<DB::Compiler, SqlxError>(node)?;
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

/// Runs a raw SQL statement through SQLx and returns the affected row count.
pub(crate) async fn raw_on<DB>(connection: &mut DB::Connection, sql: &str) -> Result<u64, SqlxError>
where
    DB: SqlxBackend,
    for<'c> &'c mut DB::Connection: Executor<'c, Database = DB>,
    for<'q> DB::Arguments<'q>: IntoArguments<'q, DB>,
{
    let result = sqlx::query::<DB>(sql).execute(connection).await?;
    Ok(DB::rows_affected(&result))
}
