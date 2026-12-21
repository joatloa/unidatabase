//! SQLite backend for the shared SQLx adapter.

use async_trait::async_trait;
use sqlx::{
    Column, Row, TypeInfo, ValueRef,
    pool::PoolConnection,
    sqlite::{Sqlite, SqlitePoolOptions},
};
use uniquery::{
    compiler::SqliteDialect,
    node::{OperationNode, query::SelectQueryNode},
};

use super::common::{SqlxBackend, SqlxError, execute_on, raw_on, search_on};
use crate::{ColumnInfo, DatabaseValue, DynamicRow, adapters::common::ExecOutcome};

/// Pool of SQLx SQLite connections.
pub type SqlxSqlitePool = sqlx::SqlitePool;
/// A connection checked out of a [`SqlxSqlitePool`].
pub type SqlxSqliteConnection = PoolConnection<Sqlite>;
/// A SQLx SQLite transaction.
pub type SqlxSqliteTransaction<'a> = sqlx::Transaction<'a, Sqlite>;
/// Errors returned by the SQLx SQLite adapter.
pub type SqlxSqliteError = SqlxError;

#[async_trait]
impl SqlxBackend for Sqlite {
    type Dialect = SqliteDialect;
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

            let value = match raw.type_info().name().to_ascii_uppercase().as_str() {
                "INTEGER" | "INT" | "BIGINT" => DatabaseValue::Int(row.try_get(index)?),
                "BOOLEAN" | "BOOL" => DatabaseValue::Bool(row.try_get(index)?),
                "REAL" | "FLOAT" | "DOUBLE" => DatabaseValue::Float(row.try_get(index)?),
                "BLOB" => DatabaseValue::Bytes(row.try_get(index)?),
                "TEXT" | "VARCHAR" | "CHAR" | "CLOB" => DatabaseValue::String(row.try_get(index)?),
                other => {
                    return Err(SqlxError::UnsupportedValue(format!(
                        "SQLite returned unsupported storage type `{other}` for column `{}`",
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
        Some(result.last_insert_rowid())
    }

    async fn search_query(
        connection: &mut Self::Connection,
        node: SelectQueryNode,
    ) -> Result<Vec<DynamicRow>, SqlxError> {
        search_on::<Sqlite>(connection, node).await
    }

    async fn execute_query(
        connection: &mut Self::Connection,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, SqlxError> {
        execute_on::<Sqlite>(connection, node, want_insert_id).await
    }

    async fn raw_query(connection: &mut Self::Connection, sql: &str) -> Result<u64, SqlxError> {
        raw_on::<Sqlite>(connection, sql).await
    }
}

/// Builds a SQLx SQLite pool for `url`, holding at most `max_connections`
/// connections.
pub async fn connect_sqlite_pool(
    url: &str,
    max_connections: u32,
) -> Result<SqlxSqlitePool, SqlxError> {
    Ok(SqlitePoolOptions::new()
        .max_connections(max_connections)
        .connect(url)
        .await?)
}

/// Creates a single-connection in-memory SQLx SQLite pool.
pub async fn in_memory_sqlite_pool() -> Result<SqlxSqlitePool, SqlxError> {
    Ok(SqlitePoolOptions::new()
        .max_connections(1)
        .min_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await?)
}
