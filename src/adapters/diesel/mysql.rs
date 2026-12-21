//! MySQL adapter built on Diesel Async.

use diesel::{
    deserialize::{self, FromSql},
    mysql::{Mysql, MysqlType, MysqlValue},
    sql_types::{BigInt, Double, Text},
};
use diesel_async::pooled_connection::{
    AsyncDieselConnectionManager,
    deadpool::{Object as DieselObject, Pool as DieselPool},
};
use diesel_dynamic_schema::dynamic_value::Any;
use uniquery::compiler::MysqlDialect;

use super::capabilities::{impl_diesel_capabilities, impl_diesel_contexts};
use super::common::{DieselBackend, DieselError, diesel_ops};
use crate::DatabaseValue;

/// Errors returned by the Diesel MySQL adapter.
///
/// This is an alias for the shared [`DieselError`] type.
pub type DieselMySqlError = DieselError;

// -------------------- Backend Type Aliases & Constructors --------------------

/// Native asynchronous Diesel connection for this backend.
pub type DieselMySqlRawConnection = diesel_async::AsyncMysqlConnection;
/// The pool of [`DieselMySqlRawConnection`]s (a `deadpool` pool).
pub type DieselMySqlPool = DieselPool<DieselMySqlRawConnection>;
/// A connection checked out of a [`DieselMySqlPool`]; returned to the pool
/// when dropped.
pub type DieselMySqlConnection = DieselObject<DieselMySqlRawConnection>;

/// Builds a Diesel Async MySQL pool for `url`, holding at most
/// `max_connections` connections.
///
/// Connections are opened lazily, so a bad `url` surfaces when the first
/// connection is acquired rather than here.
///
/// # Examples
///
/// ```no_run
/// use unidatabase::Poolable;
/// use unidatabase::adapters::diesel::{DieselMySqlError, connect_mysql_pool};
///
/// # async fn demo() -> Result<(), DieselMySqlError> {
/// let pool = connect_mysql_pool("mysql://user:password@localhost/app", 5).await?;
/// let _connection = pool.acquire().await?;
/// # Ok(())
/// # }
/// ```
pub async fn connect_mysql_pool(
    url: &str,
    max_connections: usize,
) -> Result<DieselMySqlPool, DieselMySqlError> {
    let manager = AsyncDieselConnectionManager::<DieselMySqlRawConnection>::new(url);
    DieselPool::builder(manager)
        .max_size(max_connections)
        .build()
        .map_err(|error| DieselMySqlError::Pool(error.to_string()))
}

// -------------------- Backend Configuration & Capabilities --------------------

impl DieselBackend for Mysql {
    type Error = DieselMySqlError;
    type Dialect = MysqlDialect;

    fn pool_error(message: String) -> Self::Error {
        DieselMySqlError::Pool(message)
    }

    fn query_error(error: diesel::result::Error) -> Self::Error {
        DieselMySqlError::Query(error)
    }
}

diesel_ops!(
    backend: Mysql,
    error: DieselMySqlError,
    dialect: MysqlDialect,
    null_sql: diesel::sql_types::Nullable<Text>,
    null_value: Option<String>,
    null_expr: None,
    last_insert_sql: Some("SELECT LAST_INSERT_ID() AS id"),
);

impl_diesel_contexts!(
    backend: Mysql,
    error: DieselMySqlError,
    raw: DieselMySqlRawConnection,
    object: DieselMySqlConnection,
    pool: DieselMySqlPool,
    search: search_on,
    execute: execute_on,
    execute_raw: execute_raw_on,
);

impl_diesel_capabilities!(
    DieselMySqlRawConnection,
    DieselMySqlConnection,
    DieselMySqlPool,
    DieselMySqlError,
);

macro_rules! impl_mysql_extras {
    ($ty:ty) => {
        $crate::adapters::common::impl_server_schema_capabilities!(
            [impl] $ty, DieselMySqlError
        );
    };
}

impl_mysql_extras!(DieselMySqlRawConnection);
impl_mysql_extras!(DieselMySqlConnection);
impl_mysql_extras!(DieselMySqlPool);

// -------------------- Dynamic Value Deserialization --------------------

impl FromSql<Any, Mysql> for DatabaseValue {
    fn from_sql(value: MysqlValue<'_>) -> deserialize::Result<Self> {
        match value.value_type() {
            MysqlType::Tiny => <i8 as FromSql<diesel::sql_types::TinyInt, Mysql>>::from_sql(value)
                .map(|v| DatabaseValue::Int(v as i64)),
            MysqlType::UnsignedTiny => <u8 as FromSql<
                diesel::sql_types::Unsigned<diesel::sql_types::TinyInt>,
                Mysql,
            >>::from_sql(value)
            .map(|v| DatabaseValue::Int(v as i64)),
            MysqlType::Short => {
                <i16 as FromSql<diesel::sql_types::SmallInt, Mysql>>::from_sql(value)
                    .map(|v| DatabaseValue::Int(v as i64))
            }
            MysqlType::UnsignedShort => <u16 as FromSql<
                diesel::sql_types::Unsigned<diesel::sql_types::SmallInt>,
                Mysql,
            >>::from_sql(value)
            .map(|v| DatabaseValue::Int(v as i64)),
            MysqlType::Long => <i32 as FromSql<diesel::sql_types::Integer, Mysql>>::from_sql(value)
                .map(|v| DatabaseValue::Int(v as i64)),
            MysqlType::UnsignedLong => <u32 as FromSql<
                diesel::sql_types::Unsigned<diesel::sql_types::Integer>,
                Mysql,
            >>::from_sql(value)
            .map(|v| DatabaseValue::Int(v as i64)),
            MysqlType::LongLong => {
                <i64 as FromSql<BigInt, Mysql>>::from_sql(value).map(DatabaseValue::Int)
            }
            MysqlType::UnsignedLongLong => {
                <u64 as FromSql<diesel::sql_types::Unsigned<BigInt>, Mysql>>::from_sql(value)
                    .and_then(|v| {
                        i64::try_from(v)
                            .map(DatabaseValue::Int)
                            .map_err(|_| "MySQL unsigned BIGINT exceeds signed i64".into())
                    })
            }
            MysqlType::Float => <f32 as FromSql<diesel::sql_types::Float, Mysql>>::from_sql(value)
                .map(|v| DatabaseValue::Float(v as f64)),
            MysqlType::Double => {
                <f64 as FromSql<Double, Mysql>>::from_sql(value).map(DatabaseValue::Float)
            }
            MysqlType::String | MysqlType::Enum | MysqlType::Set => {
                <String as FromSql<Text, Mysql>>::from_sql(value).map(DatabaseValue::String)
            }
            // The MySQL wire protocol groups TEXT and BLOB under `Blob`. Preserve
            // valid UTF-8 as text and retain non-UTF-8 payloads as bytes.
            MysqlType::Blob => match std::str::from_utf8(value.as_bytes()) {
                Ok(text) => Ok(DatabaseValue::String(text.to_owned())),
                Err(_) => Ok(DatabaseValue::Bytes(value.as_bytes().to_vec())),
            },
            MysqlType::Bit => Ok(DatabaseValue::Bytes(value.as_bytes().to_vec())),
            MysqlType::Numeric => {
                Err("MySQL DECIMAL values are not represented by DatabaseValue".into())
            }
            other => Err(format!("Unsupported MySQL type {other:?}").into()),
        }
    }
}
