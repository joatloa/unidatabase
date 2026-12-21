//! PostgreSQL backend for the shared SQLx adapter.

use async_trait::async_trait;
use sqlx::{
    Column, Database, Encode, Row, Type, TypeInfo,
    encode::IsNull,
    pool::PoolConnection,
    postgres::{PgTypeInfo, Postgres},
};
use uniquery::{
    compiler::PostgresDialect,
    node::{OperationNode, query::SelectQueryNode},
};

use super::{
    driver::{SqlxBackend, SqlxDriver, execute_on, raw_on, search_on},
    error::SqlxError,
};
use crate::{
    DatabaseValue, DynamicRow,
    adapters::shared::{
        ExecOutcome, SELECT_MIGRATION_IDS, SupportsMaterializedViews, SupportsMerge,
        SupportsSchemas, SupportsTypes,
    },
};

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

// -------------------- Optional dialect features --------------------

impl SupportsSchemas for SqlxDriver<Postgres> {}
impl SupportsMerge for SqlxDriver<Postgres> {}
impl SupportsTypes for SqlxDriver<Postgres> {}
impl SupportsMaterializedViews for SqlxDriver<Postgres> {}

#[async_trait]
impl SqlxBackend for Postgres {
    type Compiler = PostgresDialect;
    const DIALECT: crate::Dialect = crate::Dialect::Postgres;
    type Null = PgNull;

    fn null() -> Self::Null {
        PgNull
    }

    fn decode_value(row: &Self::Row, index: usize) -> Result<DatabaseValue, SqlxError> {
        let column = &row.columns()[index];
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
        Ok(value)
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
        raw_on::<Self>(connection, sql).await
    }

    async fn migration_ids(connection: &mut Self::Connection) -> Result<Vec<String>, SqlxError> {
        Ok(sqlx::query_scalar::<Postgres, String>(SELECT_MIGRATION_IDS)
            .fetch_all(connection)
            .await?)
    }
}
