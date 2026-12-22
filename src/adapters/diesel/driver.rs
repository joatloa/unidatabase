//! Shared Diesel Async query execution, backend behavior and row mapping.

use std::marker::PhantomData;

use async_trait::async_trait;
use diesel::{
    QueryableByName,
    backend::Backend,
    deserialize::{self, FromSqlRow},
    query_builder::{BoxedSqlQuery, Query, QueryFragment, QueryId, SqlQuery},
    serialize::ToSql,
    sql_types::{BigInt, Binary, Bool, Double, HasSqlType, Text, Untyped},
};
use diesel_async::{
    AsyncConnection, AsyncConnectionCore, RunQueryDsl,
    methods::{ExecuteDsl, LoadQuery},
};
use diesel_dynamic_schema::dynamic_value::{Any, DynamicRow as DieselDynamicRow, NamedField};
use uniquery::{
    compiler::SqlCompiler,
    node::{OperationNode, query::SelectQueryNode},
};

use crate::{
    Adapter, DatabaseValue, Dialect, DynamicRow,
    adapters::shared::{
        DatabaseParam, Driver, ExecOutcome, SELECT_MIGRATION_IDS, compile_dialect, database_params,
    },
};

use super::error::DieselError;

/// Diesel dynamic row with nullable named fields.
pub(crate) type RawDynamicRow = DieselDynamicRow<NamedField<Option<DatabaseValue>>>;

#[derive(QueryableByName)]
pub(crate) struct MigrationIdRow {
    #[diesel(sql_type = Text)]
    id: String,
}

pub(crate) async fn migration_ids_generic<C>(connection: &mut C) -> Result<Vec<String>, DieselError>
where
    C: AsyncConnectionCore + Send,
    C::Backend: Backend + 'static,
    SqlQuery: QueryFragment<C::Backend> + QueryId + Send,
    for<'q> SqlQuery: LoadQuery<'q, C, MigrationIdRow>,
{
    let rows: Vec<MigrationIdRow> = diesel::sql_query(SELECT_MIGRATION_IDS)
        .load(connection)
        .await?;
    Ok(rows.into_iter().map(|row| row.id).collect())
}

/// Converts a Diesel dynamic row into an owned Unidatabase row.
pub(crate) fn map_row(row: RawDynamicRow) -> DynamicRow {
    let mut columns = Vec::with_capacity(row.len());
    let mut values = Vec::with_capacity(row.len());

    for field in &row {
        columns.push(crate::ColumnInfo {
            name: field.name.clone(),
            type_name: None,
            nullable: None,
        });
        values.push(field.value.clone().unwrap_or(DatabaseValue::Null));
    }

    DynamicRow::new(columns, values)
}

/// Boxes `sql` and binds validated parameters to it, in order.
fn bind_all<DB, NullSql, Null>(
    sql: String,
    params: Vec<DatabaseParam>,
    null: impl Fn() -> Null,
) -> BoxedSqlQuery<'static, DB, SqlQuery>
where
    DB: Backend
        + 'static
        + HasSqlType<NullSql>
        + HasSqlType<Bool>
        + HasSqlType<BigInt>
        + HasSqlType<Double>
        + HasSqlType<Text>
        + HasSqlType<Binary>,
    NullSql: diesel::sql_types::SqlType + Send + 'static,
    Null: ToSql<NullSql, DB> + Send + 'static,
    bool: ToSql<Bool, DB> + Send + 'static,
    i64: ToSql<BigInt, DB> + Send + 'static,
    f64: ToSql<Double, DB> + Send + 'static,
    String: ToSql<Text, DB> + Send + 'static,
    Vec<u8>: ToSql<Binary, DB> + Send + 'static,
{
    let mut query: BoxedSqlQuery<'static, DB, SqlQuery> = diesel::sql_query(sql).into_boxed::<DB>();
    for param in params {
        query = match param {
            DatabaseParam::Null => query.bind::<NullSql, Null>(null()),
            DatabaseParam::Bool(value) => query.bind::<Bool, bool>(value),
            DatabaseParam::Int(value) => query.bind::<BigInt, i64>(value),
            DatabaseParam::Float(value) => query.bind::<Double, f64>(value),
            DatabaseParam::String(value) => query.bind::<Text, String>(value),
            DatabaseParam::Bytes(value) => query.bind::<Binary, Vec<u8>>(value),
        };
    }
    query
}

/// Compiles and runs a `SELECT` through Diesel Async over a generic connection.
pub(crate) async fn search_generic<C, D, NullSql, Null>(
    connection: &mut C,
    node: SelectQueryNode,
    null: impl Fn() -> Null,
) -> Result<Vec<DynamicRow>, DieselError>
where
    C: AsyncConnectionCore + Send,
    C::Backend: Backend
        + 'static
        + HasSqlType<NullSql>
        + HasSqlType<Bool>
        + HasSqlType<BigInt>
        + HasSqlType<Double>
        + HasSqlType<Text>
        + HasSqlType<Binary>,
    D: SqlCompiler,
    NullSql: diesel::sql_types::SqlType + Send + 'static,
    Null: ToSql<NullSql, C::Backend> + Send + 'static,
    bool: ToSql<Bool, C::Backend> + Send + 'static,
    i64: ToSql<BigInt, C::Backend> + Send + 'static,
    f64: ToSql<Double, C::Backend> + Send + 'static,
    String: ToSql<Text, C::Backend> + Send + 'static,
    Vec<u8>: ToSql<Binary, C::Backend> + Send + 'static,
    BoxedSqlQuery<'static, C::Backend, SqlQuery>:
        Query<SqlType = Untyped> + QueryFragment<C::Backend> + QueryId + Send,
    RawDynamicRow: FromSqlRow<Untyped, C::Backend> + Send + 'static,
{
    let compiled = compile_dialect::<D, DieselError>(node)?;
    let params = database_params::<DieselError>(compiled.parameters)?;
    let query = bind_all::<C::Backend, NullSql, Null>(compiled.sql, params, null);
    let rows: Vec<RawDynamicRow> = query.load(connection).await?;
    Ok(rows.into_iter().map(map_row).collect())
}

/// Compiles `node` and binds its parameters into a boxed Diesel query.
pub(crate) fn statement<DB, D, NullSql, Null>(
    node: OperationNode,
    null: impl Fn() -> Null,
) -> Result<BoxedSqlQuery<'static, DB, SqlQuery>, DieselError>
where
    DB: Backend
        + 'static
        + HasSqlType<NullSql>
        + HasSqlType<Bool>
        + HasSqlType<BigInt>
        + HasSqlType<Double>
        + HasSqlType<Text>
        + HasSqlType<Binary>,
    D: SqlCompiler,
    NullSql: diesel::sql_types::SqlType + Send + 'static,
    Null: ToSql<NullSql, DB> + Send + 'static,
    bool: ToSql<Bool, DB> + Send + 'static,
    i64: ToSql<BigInt, DB> + Send + 'static,
    f64: ToSql<Double, DB> + Send + 'static,
    String: ToSql<Text, DB> + Send + 'static,
    Vec<u8>: ToSql<Binary, DB> + Send + 'static,
{
    let compiled = compile_dialect::<D, DieselError>(node)?;
    let params = database_params::<DieselError>(compiled.parameters)?;
    Ok(bind_all::<DB, NullSql, Null>(compiled.sql, params, null))
}

#[cfg(any(feature = "diesel-postgres", feature = "diesel-mysql"))]
/// Compiles and runs a non-query statement through Diesel Async over a generic
/// connection. It reports no insert id; retrieving one is backend-specific.
pub(crate) async fn execute_generic<C, D, NullSql, Null>(
    connection: &mut C,
    node: OperationNode,
    null: impl Fn() -> Null,
) -> Result<ExecOutcome, DieselError>
where
    C: AsyncConnectionCore + Send,
    C::Backend: Backend
        + 'static
        + HasSqlType<NullSql>
        + HasSqlType<Bool>
        + HasSqlType<BigInt>
        + HasSqlType<Double>
        + HasSqlType<Text>
        + HasSqlType<Binary>,
    D: SqlCompiler,
    NullSql: diesel::sql_types::SqlType + Send + 'static,
    Null: ToSql<NullSql, C::Backend> + Send + 'static,
    bool: ToSql<Bool, C::Backend> + Send + 'static,
    i64: ToSql<BigInt, C::Backend> + Send + 'static,
    f64: ToSql<Double, C::Backend> + Send + 'static,
    String: ToSql<Text, C::Backend> + Send + 'static,
    Vec<u8>: ToSql<Binary, C::Backend> + Send + 'static,
    BoxedSqlQuery<'static, C::Backend, SqlQuery>:
        QueryFragment<C::Backend> + QueryId + Send + ExecuteDsl<C>,
{
    let query = statement::<C::Backend, D, NullSql, Null>(node, null)?;
    let rows_affected = query.execute(connection).await? as u64;

    Ok(ExecOutcome {
        rows_affected,
        last_insert_id: None,
    })
}

/// Runs raw SQL through Diesel Async over a generic connection.
pub(crate) async fn execute_raw_generic<C>(
    connection: &mut C,
    sql: &str,
) -> Result<u64, DieselError>
where
    C: AsyncConnectionCore + Send,
    C::Backend: Backend + 'static,
    SqlQuery: QueryFragment<C::Backend> + QueryId + Send + ExecuteDsl<C>,
{
    Ok(diesel::sql_query(sql).execute(connection).await? as u64)
}

/// Decodes dynamically typed database values for one backend.
pub(crate) trait DieselValueDecode: Backend {
    /// Converts one raw Diesel value into a backend-neutral [`DatabaseValue`].
    fn decode_value(raw: Self::RawValue<'_>) -> deserialize::Result<DatabaseValue>;
}

impl<DB: DieselValueDecode> diesel::deserialize::FromSql<Any, DB> for DatabaseValue {
    fn from_sql(value: DB::RawValue<'_>) -> deserialize::Result<Self> {
        DB::decode_value(value)
    }
}

/// Backend-specific behavior shared by Diesel connection types.
#[async_trait]
pub(crate) trait DieselBackend:
    AsyncConnection + AsyncConnectionCore + Send + Sized + 'static
{
    /// Uniquery dialect used to compile operations for this backend.
    type Compiler: SqlCompiler;
    const DIALECT: Dialect;

    /// Compiles and runs a `SELECT` on this connection.
    async fn search_query(&mut self, node: SelectQueryNode)
    -> Result<Vec<DynamicRow>, DieselError>;
    /// Compiles and runs a non-query statement on this connection.
    async fn execute_query(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, DieselError>;
    /// Runs a raw SQL statement on this connection.
    async fn raw_query(&mut self, sql: &str) -> Result<u64, DieselError>;
    /// Reads the migration identifiers from the tracking table.
    async fn migration_ids(&mut self) -> Result<Vec<String>, DieselError>;
}

/// [`Driver`] for any Diesel Async connection.
pub struct DieselDriver<C>(PhantomData<C>);

#[async_trait]
impl<C: DieselBackend> Driver for DieselDriver<C> {
    type Connection = C;
    type Error = DieselError;

    const ADAPTER: Adapter = Adapter::Diesel;
    const DIALECT: Dialect = C::DIALECT;

    async fn search(
        connection: &mut C,
        node: SelectQueryNode,
    ) -> Result<Vec<DynamicRow>, DieselError> {
        connection.search_query(node).await
    }

    async fn execute(
        connection: &mut C,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, DieselError> {
        connection.execute_query(node, want_insert_id).await
    }

    async fn execute_raw(connection: &mut C, sql: &str) -> Result<u64, DieselError> {
        connection.raw_query(sql).await
    }

    async fn migration_ids(connection: &mut C) -> Result<Vec<String>, DieselError> {
        connection.migration_ids().await
    }

    async fn run_migration(
        connection: &mut C,
        body: &str,
        tracking: &str,
    ) -> Result<(), DieselError> {
        connection
            .transaction::<_, DieselError, _>(async |transaction| {
                diesel_async::SimpleAsyncConnection::batch_execute(transaction, body).await?;
                transaction.raw_query(tracking).await?;
                Ok(())
            })
            .await
    }
}
