//! SQLite backend for the shared SQLx adapter.

use async_trait::async_trait;
use sqlx::{Column, Row, TypeInfo, ValueRef, pool::PoolConnection, sqlite::Sqlite};
use uniquery::{
    compiler::SqliteDialect,
    node::{OperationNode, query::SelectQueryNode},
};

use super::{
    driver::{SqlxBackend, execute_on, raw_on, search_on},
    error::SqlxError,
};
use crate::{
    DatabaseValue, DynamicRow,
    adapters::shared::{ExecOutcome, SELECT_MIGRATION_IDS},
};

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
    type Compiler = SqliteDialect;
    const DIALECT: crate::Dialect = crate::Dialect::Sqlite;
    type Null = Option<String>;

    fn null() -> Self::Null {
        None
    }

    fn decode_value(row: &Self::Row, index: usize) -> Result<DatabaseValue, SqlxError> {
        let raw = row.try_get_raw(index)?;
        let value = match raw.type_info().name().to_ascii_uppercase().as_str() {
            "INTEGER" | "INT" | "BIGINT" => DatabaseValue::Int(row.try_get(index)?),
            "BOOLEAN" | "BOOL" => DatabaseValue::Bool(row.try_get(index)?),
            "REAL" | "FLOAT" | "DOUBLE" => DatabaseValue::Float(row.try_get(index)?),
            "BLOB" => DatabaseValue::Bytes(row.try_get(index)?),
            "TEXT" | "VARCHAR" | "CHAR" | "CLOB" => DatabaseValue::String(row.try_get(index)?),
            other => {
                return Err(SqlxError::UnsupportedValue(format!(
                    "SQLite returned unsupported storage type `{other}` for column `{}`",
                    row.columns()[index].name()
                )));
            }
        };
        Ok(value)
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
        if want_insert_id {
            // Clear the previous id, so that a statement which inserts nothing
            // (an upsert that only updates) reports none.
            let mut handle = connection.lock_handle().await?;
            // SAFETY: the lock gives exclusive access to a live handle.
            unsafe {
                libsqlite3_sys::sqlite3_set_last_insert_rowid(handle.as_raw_handle().as_ptr(), 0)
            };
        }

        let mut outcome = execute_on::<Sqlite>(connection, node, want_insert_id).await?;
        outcome.last_insert_id = outcome.last_insert_id.filter(|id| *id != 0);
        Ok(outcome)
    }

    async fn raw_query(connection: &mut Self::Connection, sql: &str) -> Result<u64, SqlxError> {
        raw_on::<Self>(connection, sql).await
    }

    async fn migration_ids(connection: &mut Self::Connection) -> Result<Vec<String>, SqlxError> {
        Ok(sqlx::query_scalar::<Sqlite, String>(SELECT_MIGRATION_IDS)
            .fetch_all(connection)
            .await?)
    }
}
