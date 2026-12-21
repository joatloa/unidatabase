//! MySQL backend for the shared SQLx adapter.

use async_trait::async_trait;
use sqlx::{
    Column, Row, TypeInfo, ValueRef,
    mysql::{MySql, MySqlPoolOptions},
    pool::PoolConnection,
};
use uniquery::{
    compiler::MysqlDialect,
    node::{OperationNode, query::SelectQueryNode},
};

use super::common::{SqlxBackend, SqlxError, execute_on, raw_on, search_on};
use crate::{ColumnInfo, DatabaseValue, DynamicRow, adapters::common::ExecOutcome};

/// Pool of SQLx MySQL connections.
pub type SqlxMySqlPool = sqlx::MySqlPool;
/// A connection checked out of a [`SqlxMySqlPool`].
pub type SqlxMySqlConnection = PoolConnection<MySql>;
/// A SQLx MySQL transaction.
pub type SqlxMySqlTransaction<'a> = sqlx::Transaction<'a, MySql>;
/// Errors returned by the SQLx MySQL adapter.
pub type SqlxMySqlError = SqlxError;

// -------------------- Backend capability registration --------------------

macro_rules! impl_mysql_capabilities {
    ([$($impl:tt)*] $ty:ty) => {
        crate::adapters::common::impl_server_schema_capabilities!(
            [$($impl)*] $ty, SqlxError
        );
    };
}

impl_mysql_capabilities!([impl] ::sqlx::Pool<::sqlx::MySql>);
impl_mysql_capabilities!([impl] ::sqlx::pool::PoolConnection<::sqlx::MySql>);
impl_mysql_capabilities!([impl<'a>] ::sqlx::Transaction<'a, ::sqlx::MySql>);

#[async_trait]
impl SqlxBackend for MySql {
    type Dialect = MysqlDialect;
    type Null = Option<String>;

    fn null() -> Self::Null {
        None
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
                "BOOLEAN" | "BOOL" => DatabaseValue::Bool(row.try_get(index)?),
                "TINYINT" | "TINY" => DatabaseValue::Int(i64::from(row.try_get::<i8, _>(index)?)),
                "TINYINT UNSIGNED" | "TINY UNSIGNED" => {
                    DatabaseValue::Int(i64::from(row.try_get::<u8, _>(index)?))
                }
                "SMALLINT" | "SHORT" => {
                    DatabaseValue::Int(i64::from(row.try_get::<i16, _>(index)?))
                }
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
                "BLOB" | "TINYBLOB" | "MEDIUMBLOB" | "LONGBLOB" | "BINARY" | "VARBINARY"
                | "BIT" => DatabaseValue::Bytes(row.try_get(index)?),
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

            values.push(value);
        }

        Ok(DynamicRow::new(columns, values))
    }

    fn rows_affected(result: &Self::QueryResult) -> u64 {
        result.rows_affected()
    }

    fn last_insert_id(result: &Self::QueryResult) -> Option<i64> {
        i64::try_from(result.last_insert_id()).ok()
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
        raw_on::<MySql>(connection, sql).await
    }
}

/// Builds a SQLx MySQL pool for `url`, holding at most `max_connections`
/// connections.
pub async fn connect_mysql_pool(
    url: &str,
    max_connections: u32,
) -> Result<SqlxMySqlPool, SqlxError> {
    Ok(MySqlPoolOptions::new()
        .max_connections(max_connections)
        .connect(url)
        .await?)
}
