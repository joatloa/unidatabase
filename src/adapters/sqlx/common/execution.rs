//! Shared SQLx query execution and backend behavior.

use std::marker::PhantomData;

use async_trait::async_trait;
use sqlx::{
    Column, ColumnIndex, Connection, Database, Encode, Executor, IntoArguments, Row, Type,
    TypeInfo, ValueRef, query::Query,
};
use uniquery::node::{OperationNode, query::SelectQueryNode};

use uniquery::compiler::SqlCompiler;

use crate::{
    Adapter, ColumnInfo, DatabaseValue, Dialect, DynamicRow,
    adapters::common::{DatabaseParam, Driver, ExecOutcome, compile_dialect, database_params},
};

use super::error::SqlxError;

/// Backend-specific behavior for a SQLx database.
///
/// The async operations are required methods implemented by each backend module
/// so the generic capability and context implementations only need the
/// `SqlxBackend` bound.
#[async_trait]
pub(crate) trait SqlxBackend:
    Database<Connection: Connection<Database = Self>> + Sync
{
    /// Uniquery dialect used to compile operations for this backend.
    type Compiler: SqlCompiler + Default;
    const DIALECT: Dialect;
    /// Driver value bound for SQL `NULL` parameters.
    type Null: Send + 'static;

    /// Returns the driver value bound for SQL `NULL` parameters.
    fn null() -> Self::Null;

    /// Decodes the non-`NULL` value at `index`.
    fn decode_value(row: &Self::Row, index: usize) -> Result<DatabaseValue, SqlxError>;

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

/// Binds validated parameters to a query, in order.
fn bind_all<'q, DB>(
    mut query: Query<'q, DB, DB::Arguments<'q>>,
    params: Vec<DatabaseParam>,
) -> Query<'q, DB, DB::Arguments<'q>>
where
    DB: SqlxBackend,
    DB::Null: Type<DB> + Encode<'q, DB>,
    bool: Type<DB> + Encode<'q, DB>,
    i64: Type<DB> + Encode<'q, DB>,
    f64: Type<DB> + Encode<'q, DB>,
    String: Type<DB> + Encode<'q, DB>,
    Vec<u8>: Type<DB> + Encode<'q, DB>,
{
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
    query
}

/// Converts a driver row into an owned dynamic row. Column metadata and `NULL`
/// are handled here; the backend only decodes values.
fn decode_row<DB>(row: DB::Row) -> Result<DynamicRow, SqlxError>
where
    DB: SqlxBackend,
    usize: ColumnIndex<DB::Row>,
{
    let mut columns = Vec::with_capacity(row.len());
    let mut values = Vec::with_capacity(row.len());

    for (index, column) in row.columns().iter().enumerate() {
        columns.push(ColumnInfo {
            name: column.name().to_owned(),
            type_name: Some(column.type_info().name().to_owned()),
            nullable: None,
        });

        values.push(if row.try_get_raw(index)?.is_null() {
            DatabaseValue::Null
        } else {
            DB::decode_value(&row, index)?
        });
    }

    Ok(DynamicRow::new(columns, values))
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
    usize: ColumnIndex<DB::Row>,
{
    let compiled = compile_dialect::<DB::Compiler, SqlxError>(node)?;
    let params = database_params::<SqlxError>(compiled.parameters)?;
    let query = bind_all::<DB>(sqlx::query::<DB>(&compiled.sql), params);
    let rows = query.fetch_all(connection).await?;
    rows.into_iter().map(decode_row::<DB>).collect()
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
    let query = bind_all::<DB>(sqlx::query::<DB>(&compiled.sql), params);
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

/// [`Driver`] for any SQLx database.
pub struct SqlxDriver<DB>(PhantomData<DB>);

#[async_trait]
impl<DB: SqlxBackend> Driver for SqlxDriver<DB> {
    type Connection = DB::Connection;
    type Error = SqlxError;

    const ADAPTER: Adapter = Adapter::Sqlx;
    const DIALECT: Dialect = DB::DIALECT;

    async fn search(
        connection: &mut Self::Connection,
        node: SelectQueryNode,
    ) -> Result<Vec<DynamicRow>, SqlxError> {
        DB::search_query(connection, node).await
    }

    async fn execute(
        connection: &mut Self::Connection,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, SqlxError> {
        DB::execute_query(connection, node, want_insert_id).await
    }

    async fn execute_raw(connection: &mut Self::Connection, sql: &str) -> Result<u64, SqlxError> {
        DB::raw_query(connection, sql).await
    }

    async fn migration_ids(connection: &mut Self::Connection) -> Result<Vec<String>, SqlxError> {
        DB::migration_ids(connection).await
    }

    async fn run_migration(
        connection: &mut Self::Connection,
        body: &str,
        tracking: &str,
    ) -> Result<(), SqlxError> {
        let mut transaction = connection.begin().await?;
        for statement in body.split(';').map(str::trim).filter(|sql| !sql.is_empty()) {
            DB::raw_query(&mut *transaction, statement).await?;
        }
        DB::raw_query(&mut *transaction, tracking).await?;
        transaction.commit().await?;
        Ok(())
    }
}
