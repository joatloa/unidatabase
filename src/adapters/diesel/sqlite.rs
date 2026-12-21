//! SQLite adapter built on Diesel Async.

use diesel::{
    deserialize::{self, FromSql},
    sql_types::{BigInt, Binary, Double, Text},
    sqlite::{Sqlite, SqliteType, SqliteValue},
};
use diesel_async::pooled_connection::{
    AsyncDieselConnectionManager,
    deadpool::{Object as DieselObject, Pool as DieselPool},
};
use diesel_dynamic_schema::dynamic_value::Any;
use uniquery::compiler::SqliteDialect;

use super::capabilities::{impl_diesel_capabilities, impl_diesel_contexts};
use super::common::{DieselBackend, DieselError, diesel_ops};
use crate::DatabaseValue;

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

// -------------------- Backend Configuration & Capabilities --------------------

impl DieselBackend for Sqlite {
    type Error = DieselSqliteError;
    type Dialect = SqliteDialect;

    fn pool_error(message: String) -> Self::Error {
        DieselSqliteError::Pool(message)
    }

    fn query_error(error: diesel::result::Error) -> Self::Error {
        DieselSqliteError::Query(error)
    }
}

diesel_ops!(
    backend: Sqlite,
    error: DieselSqliteError,
    dialect: SqliteDialect,
    null_sql: diesel::sql_types::Nullable<Text>,
    null_value: Option<String>,
    null_expr: None,
    last_insert_sql: Some("SELECT last_insert_rowid() AS id"),
);

impl_diesel_contexts!(
    backend: Sqlite,
    error: DieselSqliteError,
    raw: DieselSqliteRawConnection,
    object: DieselSqliteConnection,
    pool: DieselSqlitePool,
    search: search_on,
    execute: execute_on,
    execute_raw: execute_raw_on,
);

impl_diesel_capabilities!(
    DieselSqliteRawConnection,
    DieselSqliteConnection,
    DieselSqlitePool,
    DieselSqliteError,
);

// -------------------- Dynamic Value Deserialization --------------------

// Diesel's Any marker allows one runtime-selected FromSql implementation to
// decode SQLite's dynamically typed result columns.
impl FromSql<Any, Sqlite> for DatabaseValue {
    fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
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
