//! PostgreSQL backend for the shared SQLx adapter.

use async_trait::async_trait;
use sqlx::{
    Column, Database, Encode, Row, Type, TypeInfo, ValueRef,
    encode::IsNull,
    pool::PoolConnection,
    postgres::{PgPoolOptions, PgTypeInfo, Postgres},
};
use uniquery::{
    compiler::PostgresDialect,
    node::{OperationNode, query::SelectQueryNode},
};

use super::common::{SqlxBackend, SqlxError, execute_on, raw_on, search_on};
use crate::{ColumnInfo, DatabaseValue, DynamicRow, adapters::common::ExecOutcome};

/// SQLx value bound as PostgreSQL's untyped `unknown` NULL.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PgNull;

impl Type<Postgres> for PgNull {
    fn type_info() -> PgTypeInfo {
        PgTypeInfo::with_name("unknown")
    }

    fn compatible(_ty: &PgTypeInfo) -> bool {
        true
    }
}

impl<'q> Encode<'q, Postgres> for PgNull {
    fn encode_by_ref(
        &self,
        _buffer: &mut <Postgres as Database>::ArgumentBuffer<'q>,
    ) -> Result<IsNull, Box<dyn std::error::Error + Send + Sync>> {
        Ok(IsNull::Yes)
    }
}

/// Pool of SQLx PostgreSQL connections.
pub type SqlxPostgresPool = sqlx::PgPool;
/// A connection checked out of a [`SqlxPostgresPool`].
pub type SqlxPostgresConnection = PoolConnection<Postgres>;
/// A SQLx PostgreSQL transaction.
pub type SqlxPostgresTransaction<'a> = sqlx::Transaction<'a, Postgres>;
/// Errors returned by the SQLx PostgreSQL adapter.
pub type SqlxPostgresError = SqlxError;

// -------------------- Backend capability registration --------------------

macro_rules! impl_postgres_capabilities {
    ([$($impl:tt)*] $ty:ty) => {
        crate::adapters::common::impl_server_schema_capabilities!(
            [$($impl)*] $ty, SqlxError
        );
        crate::adapters::common::impl_mergeable_capability!(
            [$($impl)*] $ty, SqlxError
        );
        crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, SqlxError,
            TypeCreatable, create_type, CreateTypeNode
        );
        crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, SqlxError,
            TypeDroppable, drop_type, DropTypeNode
        );
        crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, SqlxError,
            TypeAlterable, alter_type, AlterTypeNode
        );
        crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, SqlxError,
            MaterializedViewRefreshable,
            refresh_materialized_view,
            RefreshMaterializedViewNode
        );
    };
}

impl_postgres_capabilities!([impl] ::sqlx::Pool<::sqlx::Postgres>);
impl_postgres_capabilities!([impl] ::sqlx::pool::PoolConnection<::sqlx::Postgres>);
impl_postgres_capabilities!([impl<'a>] ::sqlx::Transaction<'a, ::sqlx::Postgres>);

#[async_trait]
impl SqlxBackend for Postgres {
    type Dialect = PostgresDialect;
    type Null = PgNull;

    fn null() -> Self::Null {
        PgNull
    }

    fn decode(row: Self::Row) -> Result<DynamicRow, SqlxError> {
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

            let value = match column.type_info().name().to_ascii_uppercase().as_str() {
                "BOOL" => DatabaseValue::Bool(row.try_get(index)?),
                "INT2" => DatabaseValue::Int(i64::from(row.try_get::<i16, _>(index)?)),
                "INT4" => DatabaseValue::Int(i64::from(row.try_get::<i32, _>(index)?)),
                "INT8" => DatabaseValue::Int(row.try_get(index)?),
                "FLOAT4" => DatabaseValue::Float(f64::from(row.try_get::<f32, _>(index)?)),
                "FLOAT8" => DatabaseValue::Float(row.try_get(index)?),
                "BYTEA" => DatabaseValue::Bytes(row.try_get(index)?),
                "TEXT" | "VARCHAR" | "BPCHAR" | "CHAR" | "NAME" => {
                    DatabaseValue::String(row.try_get(index)?)
                }
                other => {
                    return Err(SqlxError::UnsupportedValue(format!(
                        "PostgreSQL type `{other}` for column `{}` cannot be represented as DatabaseValue",
                        column.name()
                    )));
                }
            };

            values.push(value);
        }

        Ok(DynamicRow::new(columns, values))
    }

    fn rows_affected(result: &Self::QueryResult) -> u64 {
        result.rows_affected()
    }

    fn last_insert_id(_result: &Self::QueryResult) -> Option<i64> {
        None
    }

    async fn search_query(
        connection: &mut Self::Connection,
        node: SelectQueryNode,
    ) -> Result<Vec<DynamicRow>, SqlxError> {
        search_on::<Postgres>(connection, node).await
    }

    async fn execute_query(
        connection: &mut Self::Connection,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, SqlxError> {
        execute_on::<Postgres>(connection, node, want_insert_id).await
    }

    async fn raw_query(connection: &mut Self::Connection, sql: &str) -> Result<u64, SqlxError> {
        raw_on::<Postgres>(connection, sql).await
    }
}

/// Builds a SQLx PostgreSQL pool for `url`, holding at most `max_connections`
/// connections.
pub async fn connect_postgres_pool(
    url: &str,
    max_connections: u32,
) -> Result<SqlxPostgresPool, SqlxError> {
    Ok(PgPoolOptions::new()
        .max_connections(max_connections)
        .connect(url)
        .await?)
}
