//! MySQL backend for the shared SQLx adapter.

use async_trait::async_trait;
use sqlx::{Column, Row, TypeInfo, mysql::MySql, pool::PoolConnection};
use uniquery::{
    compiler::MysqlDialect,
    node::{OperationNode, query::SelectQueryNode},
};

use super::{
    driver::{SqlxBackend, SqlxDriver, execute_on, raw_on, search_on},
    error::SqlxError,
};
use crate::{
    DatabaseValue, DynamicRow,
    adapters::shared::{ExecOutcome, SELECT_MIGRATION_IDS, SupportsSchemas},
};

/// Pool of SQLx MySQL connections.
pub type SqlxMySqlPool = sqlx::MySqlPool;
/// A connection checked out of a [`SqlxMySqlPool`].
pub type SqlxMySqlConnection = PoolConnection<MySql>;
/// A SQLx MySQL transaction.
pub type SqlxMySqlTransaction<'a> = sqlx::Transaction<'a, MySql>;
/// Errors returned by the SQLx MySQL adapter.
pub type SqlxMySqlError = SqlxError;

// -------------------- Optional dialect features --------------------

impl SupportsSchemas for SqlxDriver<MySql> {}

#[async_trait]
impl SqlxBackend for MySql {
    type Compiler = MysqlDialect;
    const DIALECT: crate::Dialect = crate::Dialect::MySql;
    type Null = Option<String>;

    fn null() -> Self::Null {
        None
    }

    fn decode_value(row: &Self::Row, index: usize) -> Result<DatabaseValue, SqlxError> {
        let column = &row.columns()[index];
        let value = match column.type_info().name().to_ascii_uppercase().as_str() {
            "BOOLEAN" | "BOOL" => DatabaseValue::Bool(row.try_get(index)?),
            "TINYINT" | "TINY" => DatabaseValue::Int(i64::from(row.try_get::<i8, _>(index)?)),
            "TINYINT UNSIGNED" | "TINY UNSIGNED" => {
                DatabaseValue::Int(i64::from(row.try_get::<u8, _>(index)?))
            }
            "SMALLINT" | "SHORT" => DatabaseValue::Int(i64::from(row.try_get::<i16, _>(index)?)),
            "SMALLINT UNSIGNED" | "SHORT UNSIGNED" => {
                DatabaseValue::Int(i64::from(row.try_get::<u16, _>(index)?))
            }
            "INT" | "INTEGER" | "MEDIUMINT" | "INT24" | "LONG" => {
                DatabaseValue::Int(i64::from(row.try_get::<i32, _>(index)?))
            }
            "INT UNSIGNED" | "INTEGER UNSIGNED" | "MEDIUMINT UNSIGNED" | "INT24 UNSIGNED"
            | "LONG UNSIGNED" => DatabaseValue::Int(i64::from(row.try_get::<u32, _>(index)?)),
            "BIGINT" | "LONGLONG" => DatabaseValue::Int(row.try_get(index)?),
            "BIGINT UNSIGNED" | "LONGLONG UNSIGNED" => {
                let value: u64 = row.try_get(index)?;
                DatabaseValue::Int(i64::try_from(value).map_err(|_| {
                    SqlxError::UnsupportedValue(
                        "MySQL unsigned BIGINT exceeds DatabaseValue's i64 range".into(),
                    )
                })?)
            }
            "FLOAT" => DatabaseValue::Float(f64::from(row.try_get::<f32, _>(index)?)),
            "DOUBLE" | "REAL" => DatabaseValue::Float(row.try_get(index)?),
            "BLOB" | "TINYBLOB" | "MEDIUMBLOB" | "LONGBLOB" | "BINARY" | "VARBINARY" | "BIT" => {
                DatabaseValue::Bytes(row.try_get(index)?)
            }
            "TEXT" | "TINYTEXT" | "MEDIUMTEXT" | "LONGTEXT" | "VARCHAR" | "CHAR" | "STRING"
            | "VAR_STRING" | "ENUM" => DatabaseValue::String(row.try_get(index)?),
            "JSON" => {
                let value: sqlx::types::JsonValue = row.try_get(index)?;
                DatabaseValue::String(value.to_string())
            }
            "SET" => {
                return Err(SqlxError::UnsupportedValue(format!(
                    "MySQL SET column `{}` is not supported by this adapter",
                    column.name()
                )));
            }
            other => {
                return Err(SqlxError::UnsupportedValue(format!(
                    "MySQL type `{other}` for column `{}` cannot be represented as DatabaseValue",
                    column.name()
                )));
            }
        };
        Ok(value)
    }

    fn rows_affected(result: &Self::QueryResult) -> u64 {
        result.rows_affected()
    }

    fn last_insert_id(result: &Self::QueryResult) -> Option<i64> {
        // Zero means no AUTO_INCREMENT value was generated.
        i64::try_from(result.last_insert_id())
            .ok()
            .filter(|id| *id != 0)
    }

    async fn search_query(
        connection: &mut Self::Connection,
        node: SelectQueryNode,
    ) -> Result<Vec<DynamicRow>, SqlxError> {
        search_on::<MySql>(connection, node).await
    }

    async fn execute_query(
        connection: &mut Self::Connection,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, SqlxError> {
        execute_on::<MySql>(connection, node, want_insert_id).await
    }

    async fn raw_query(connection: &mut Self::Connection, sql: &str) -> Result<u64, SqlxError> {
        raw_on::<Self>(connection, sql).await
    }

    async fn migration_ids(connection: &mut Self::Connection) -> Result<Vec<String>, SqlxError> {
        Ok(sqlx::query_scalar::<MySql, String>(SELECT_MIGRATION_IDS)
            .fetch_all(connection)
            .await?)
    }
}
