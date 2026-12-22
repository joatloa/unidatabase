//! SQLite adapter built on Diesel Async.

use std::num::NonZeroI64;

use async_trait::async_trait;
use diesel::{
    SqliteConnection,
    deserialize::{self, FromSql},
    sql_types::{BigInt, Binary, Double, Nullable, Text},
    sqlite::{Sqlite, SqliteType, SqliteValue},
};
use diesel_async::{
    pooled_connection::deadpool::{Object as DieselObject, Pool as DieselPool},
    sync_connection_wrapper::SyncConnectionWrapper,
};
use uniquery::{
    compiler::SqliteDialect,
    node::{OperationNode, query::SelectQueryNode},
};

use super::{
    driver::{
        DieselBackend, DieselValueDecode, execute_raw_generic, migration_ids_generic,
        search_generic, statement,
    },
    error::DieselError,
};
use crate::{DatabaseValue, DynamicRow, adapters::shared::ExecOutcome};

/// Errors returned by the Diesel SQLite adapter.
///
/// This is an alias for the shared [`DieselError`] type.
pub type DieselSqliteError = DieselError;

// -------------------- Backend Type Aliases --------------------

/// Diesel Async's SQLite wrapper runs synchronous SQLite work on a blocking
/// thread. This is the backend's native connection type for this adapter.
pub type DieselSqliteRawConnection = SyncConnectionWrapper<SqliteConnection>;
/// The pool of [`DieselSqliteRawConnection`]s (a `deadpool` pool).
pub type DieselSqlitePool = DieselPool<DieselSqliteRawConnection>;
/// A connection checked out of a [`DieselSqlitePool`]; returned to the pool
/// when dropped.
pub type DieselSqliteConnection = DieselObject<DieselSqliteRawConnection>;

#[async_trait]
impl DieselBackend for DieselSqliteRawConnection {
    type Compiler = SqliteDialect;
    const DIALECT: crate::Dialect = crate::Dialect::Sqlite;

    async fn search_query(
        &mut self,
        node: SelectQueryNode,
    ) -> Result<Vec<DynamicRow>, DieselError> {
        search_generic::<Self, SqliteDialect, Nullable<Text>, Option<String>>(self, node, || None)
            .await
    }

    async fn execute_query(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, DieselError> {
        let query =
            statement::<Sqlite, SqliteDialect, Nullable<Text>, Option<String>>(node, || None)?;

        // One hop to the blocking thread covers the statement and the id.
        let outcome = self
            .spawn_blocking(move |connection| {
                if want_insert_id {
                    // Clear the previous id, so that a statement which inserts
                    // nothing (an upsert that only updates) reports none.
                    // SAFETY: the handle is live for the closure, and this call
                    // changes no state that Diesel manages.
                    unsafe {
                        connection.with_raw_connection(|raw| {
                            libsqlite3_sys::sqlite3_set_last_insert_rowid(raw, 0)
                        })
                    };
                }

                let rows_affected = diesel::RunQueryDsl::execute(query, connection)? as u64;
                let last_insert_id = if want_insert_id && rows_affected > 0 {
                    connection.last_insert_rowid().map(NonZeroI64::get)
                } else {
                    None
                };

                Ok(ExecOutcome {
                    rows_affected,
                    last_insert_id,
                })
            })
            .await?;

        Ok(outcome)
    }

    async fn raw_query(&mut self, sql: &str) -> Result<u64, DieselError> {
        execute_raw_generic::<Self>(self, sql).await
    }

    async fn migration_ids(&mut self) -> Result<Vec<String>, DieselError> {
        migration_ids_generic(self).await
    }
}

// -------------------- Dynamic Value Deserialization --------------------

// Diesel's Any marker allows one runtime-selected decoder to decode SQLite's
// dynamically typed result columns.
impl DieselValueDecode for Sqlite {
    fn decode_value(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<DatabaseValue> {
        match value.value_type() {
            Some(SqliteType::Text) => {
                <String as FromSql<Text, Sqlite>>::from_sql(value).map(DatabaseValue::String)
            }
            Some(SqliteType::Binary) => {
                <Vec<u8> as FromSql<Binary, Sqlite>>::from_sql(value).map(DatabaseValue::Bytes)
            }
            // SQLite stores reals as 64-bit doubles; reading through f32 would lose precision.
            Some(SqliteType::Float | SqliteType::Double) => {
                <f64 as FromSql<Double, Sqlite>>::from_sql(value).map(DatabaseValue::Float)
            }
            Some(SqliteType::SmallInt) => {
                <i16 as FromSql<diesel::sql_types::SmallInt, Sqlite>>::from_sql(value)
                    .map(|value| DatabaseValue::Int(value as i64))
            }
            Some(SqliteType::Integer) => {
                <i32 as FromSql<diesel::sql_types::Integer, Sqlite>>::from_sql(value)
                    .map(|value| DatabaseValue::Int(value as i64))
            }
            Some(SqliteType::Long) => {
                <i64 as FromSql<BigInt, Sqlite>>::from_sql(value).map(DatabaseValue::Int)
            }
            None => Err("SQLite returned a NULL value through the non-null decoder".into()),
        }
    }
}
