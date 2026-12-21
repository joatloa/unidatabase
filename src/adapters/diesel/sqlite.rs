//! SQLite adapter built on Diesel Async.

use async_trait::async_trait;
use diesel::{
    deserialize::{self, FromSql},
    sql_types::{BigInt, Binary, Double, Nullable, Text},
    sqlite::{Sqlite, SqliteType, SqliteValue},
};
use diesel_async::pooled_connection::{
    AsyncDieselConnectionManager,
    deadpool::{Object as DieselObject, Pool as DieselPool},
};
use uniquery::{
    compiler::SqliteDialect,
    node::{OperationNode, query::SelectQueryNode},
};

use super::common::{
    DieselBackend, DieselError, DieselValueDecode, execute_generic, execute_raw_generic,
    search_generic,
};
use crate::{DatabaseValue, DynamicRow, adapters::common::ExecOutcome};

/// Errors returned by the Diesel SQLite adapter.
///
/// This is an alias for the shared [`DieselError`] type.
pub type DieselSqliteError = DieselError;

// -------------------- Backend Type Aliases & Constructors --------------------

/// Diesel Async's SQLite wrapper runs synchronous SQLite work on a blocking
/// thread. This is the backend's native connection type for this adapter.
pub type DieselSqliteRawConnection =
    diesel_async::sync_connection_wrapper::SyncConnectionWrapper<diesel::sqlite::SqliteConnection>;
/// The pool of [`DieselSqliteRawConnection`]s (a `deadpool` pool).
pub type DieselSqlitePool = DieselPool<DieselSqliteRawConnection>;
/// A connection checked out of a [`DieselSqlitePool`]; returned to the pool
/// when dropped.
pub type DieselSqliteConnection = DieselObject<DieselSqliteRawConnection>;

/// Builds a Diesel Async SQLite pool for `url`, holding at most
/// `max_connections` connections.
///
/// Connections are opened lazily, so a bad `url` surfaces when the first
/// connection is acquired rather than here.
///
/// # Examples
///
/// ```no_run
/// use unidatabase::Poolable;
/// use unidatabase::adapters::diesel::{DieselSqliteError, connect_sqlite_pool};
///
/// # async fn demo() -> Result<(), DieselSqliteError> {
/// let pool = connect_sqlite_pool("app.db", 5).await?;
/// let _connection = pool.acquire().await?;
/// # Ok(())
/// # }
/// ```
pub async fn connect_sqlite_pool(
    url: &str,
    max_connections: usize,
) -> Result<DieselSqlitePool, DieselSqliteError> {
    let manager = AsyncDieselConnectionManager::<DieselSqliteRawConnection>::new(url);
    DieselPool::builder(manager)
        .max_size(max_connections)
        .build()
        .map_err(|error| DieselSqliteError::Pool(error.to_string()))
}

/// Creates a single-connection in-memory SQLite pool.
///
/// # Examples
///
/// ```no_run
/// use unidatabase::capabilities::RawExecutable;
/// use unidatabase::adapters::diesel::{DieselSqliteError, in_memory_sqlite_pool};
///
/// # async fn demo() -> Result<(), DieselSqliteError> {
/// let mut pool = in_memory_sqlite_pool().await?;
/// pool.execute_raw("CREATE TABLE t (id INTEGER)").await?;
/// # Ok(())
/// # }
/// ```
pub async fn in_memory_sqlite_pool() -> Result<DieselSqlitePool, DieselSqliteError> {
    connect_sqlite_pool(":memory:", 1).await
}

// -------------------- Backend capability registration --------------------

crate::adapters::common::impl_adapter_capabilities!(
    [impl] DieselSqliteConnection,
    DieselError
);
crate::adapters::common::impl_adapter_capabilities!(
    [impl] DieselSqlitePool,
    DieselError
);

#[async_trait]
impl DieselBackend for DieselSqliteRawConnection {
    type Dialect = SqliteDialect;
    const LAST_INSERT_ID_SQL: Option<&'static str> = Some("SELECT last_insert_rowid() AS id");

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
        execute_generic::<Self, SqliteDialect, Nullable<Text>, Option<String>>(
            self,
            node,
            want_insert_id,
            Self::LAST_INSERT_ID_SQL,
            || None,
        )
        .await
    }

    async fn raw_query(&mut self, sql: &str) -> Result<u64, DieselError> {
        execute_raw_generic::<Self>(self, sql).await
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
