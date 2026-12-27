//! MySQL through Diesel Async.
//!
//! # Parameters
//!
//! `Decimal` values are bound as decimals. UUID, JSON and temporal values are
//! bound as their text form, which MySQL converts to the column's type; store
//! UUIDs in `CHAR(36)`.
//!
//! # Results
//!
//! Diesel reports less about a column than the server does:
//!
//! - `TINYINT(1)` and `BOOLEAN` come back as `Int`.
//! - `ENUM`, `SET` and `JSON` may come back as `Text`.
//! - Binary columns, including text columns with a `_bin` collation, come back
//!   as `Bytes`.
//! - A `NULL` comes back untyped.
//!
//! Spatial and vector types make `diesel-async` panic; convert them in the
//! query. `TIMESTAMP` is read in the session time zone.
//!
//! # Generated ids
//!
//! Only generated ids are reported, not ones given explicitly. Reading one
//! takes two extra statements per insert. When
//! `ON DUPLICATE KEY UPDATE` updates a row instead of inserting it, MySQL may
//! report that row's id.
//!
//! # Schema changes
//!
//! MySQL commits implicitly on schema changes, so neither a transaction nor a
//! failed migration can undo them.

use std::str::FromStr;

use bigdecimal::BigDecimal;
use diesel::{
    QueryableByName,
    deserialize::{self, FromSql},
    mysql::{Mysql, MysqlType, MysqlValue, data_types::MysqlTime},
    query_builder::{BoxedSqlQuery, SqlQuery},
    row::{Field, NamedRow, Row},
    sql_types::{self, BigInt, Binary, Bool, Double, Nullable, Numeric, Text, Unsigned},
};
use diesel_async::{
    AsyncMysqlConnection, RunQueryDsl, SimpleAsyncConnection, pooled_connection::deadpool::Pool,
};

use super::{
    DieselError,
    lease::Lease,
    macros::{CREATE_MIGRATION_TABLE, SELECT_MIGRATIONS, executors},
    row::RawRow,
};
use crate::interface::{DynamicRow, InsertResult, Statement, Value};

/// A MySQL connection.
pub type MySqlConnection = AsyncMysqlConnection;
/// A `deadpool` pool of [`MySqlConnection`]s.
pub type MySqlPool = Pool<MySqlConnection>;

// -------------------- Executors --------------------
//
// Generates the trait implementations. They call the functions in the next
// section.

executors! {
    connection: MySqlConnection,
    target: crate::interface::MySql,
    placeholder: "?",
}

// -------------------- Execution: called by `executors!` --------------------
//
// `executors!` calls these four functions by name to implement the traits.

async fn fetch(
    connection: &mut MySqlConnection,
    statement: Statement,
) -> Result<Vec<DynamicRow>, DieselError> {
    let rows: Vec<RawRow> = bind(statement)?.load(connection).await?;

    rows.into_iter().map(RawRow::finish).collect()
}

async fn run(connection: &mut MySqlConnection, statement: Statement) -> Result<u64, DieselError> {
    let rows_affected = bind(statement)?.execute(connection).await?;

    Ok(rows_affected as u64)
}

async fn insert(
    connection: &mut MySqlConnection,
    statement: Statement,
) -> Result<InsertResult, DieselError> {
    // `AsyncMysqlConnection` does not expose the id in the server's reply, so it
    // is queried. It is cleared first, or an insert that generates no id would
    // report an earlier one.
    connection.batch_execute("DO LAST_INSERT_ID(0)").await?;

    let rows_affected = run(connection, statement).await?;

    let rows = fetch(connection, "SELECT LAST_INSERT_ID()".into()).await?;
    let id = match rows.first().and_then(|row| row.values().first()) {
        Some(Value::UInt(id)) => i64::try_from(*id).map_err(|_| {
            DieselError::Unsupported("the generated id exceeds the signed 64-bit range".into())
        })?,
        Some(Value::Int(id)) => *id,
        _ => 0,
    };

    Ok(InsertResult {
        rows_affected,
        last_insert_id: (rows_affected > 0 && id != 0).then_some(id),
    })
}

/// Runs a script of any number of statements.
async fn run_script(connection: &mut MySqlConnection, script: &str) -> Result<(), DieselError> {
    connection.batch_execute(script).await?;

    Ok(())
}

// -------------------- Parameter binding --------------------

type MySqlQuery = BoxedSqlQuery<'static, Mysql, SqlQuery>;

fn bind(statement: Statement) -> Result<MySqlQuery, DieselError> {
    let mut query = diesel::sql_query(statement.sql).into_boxed::<Mysql>();

    for value in statement.parameters {
        query = match value {
            Value::Null(_) => query.bind::<Nullable<Text>, _>(None::<String>),
            Value::Bool(v) => query.bind::<Bool, _>(v),
            Value::Int(v) => query.bind::<BigInt, _>(v),
            Value::UInt(v) => query.bind::<Unsigned<BigInt>, _>(v),
            Value::BigInt(v) => query.bind::<Numeric, _>(decimal(&v.to_string())?),
            Value::Float(v) => query.bind::<Double, _>(v),
            Value::Bytes(v) => query.bind::<Binary, _>(v),
            Value::Decimal(v) => query.bind::<Numeric, _>(decimal(&v)?),
            Value::Text(v)
            | Value::Uuid(v)
            | Value::Json(v)
            | Value::Date(v)
            | Value::Time(v)
            | Value::Timestamp(v)
            | Value::TimestampTz(v) => query.bind::<Text, _>(v),
        };
    }

    Ok(query)
}

fn decimal(text: &str) -> Result<BigDecimal, DieselError> {
    BigDecimal::from_str(text)
        .map_err(|error| DieselError::Bind(format!("invalid decimal: {error}")))
}

// -------------------- Row decoding --------------------

impl QueryableByName<Mysql> for RawRow {
    fn build<'a>(row: &impl NamedRow<'a, Mysql>) -> deserialize::Result<Self> {
        let mut decoded = RawRow::with_capacity(Row::field_count(row));

        for index in 0..Row::field_count(row) {
            let field = Row::get(row, index).ok_or("missing column")?;

            match field.value() {
                None => decoded.push(field.field_name(), None, Ok(Value::Null(None))),
                Some(raw) => {
                    let kind = raw.value_type();
                    let value = decode_value(raw)?;
                    decoded.push(field.field_name(), Some(type_name(kind)), Ok(value));
                }
            }
        }

        Ok(decoded)
    }
}

/// The name of a type, without allocating one for every value.
fn type_name(kind: MysqlType) -> &'static str {
    match kind {
        MysqlType::Tiny => "Tiny",
        MysqlType::UnsignedTiny => "UnsignedTiny",
        MysqlType::Short => "Short",
        MysqlType::UnsignedShort => "UnsignedShort",
        MysqlType::Long => "Long",
        MysqlType::UnsignedLong => "UnsignedLong",
        MysqlType::LongLong => "LongLong",
        MysqlType::UnsignedLongLong => "UnsignedLongLong",
        MysqlType::Float => "Float",
        MysqlType::Double => "Double",
        MysqlType::Numeric => "Numeric",
        MysqlType::Time => "Time",
        MysqlType::Date => "Date",
        MysqlType::DateTime => "DateTime",
        MysqlType::Timestamp => "Timestamp",
        MysqlType::String => "String",
        MysqlType::Blob => "Blob",
        MysqlType::Bit => "Bit",
        MysqlType::Set => "Set",
        MysqlType::Enum => "Enum",
        // `MysqlType` is non-exhaustive.
        _ => "Unknown",
    }
}

fn decode_value(raw: MysqlValue<'_>) -> deserialize::Result<Value> {
    let bytes = raw.as_bytes();

    Ok(match raw.value_type() {
        // Integers arrive little-endian, in the width of the column or wider.
        MysqlType::Tiny => Value::Int(i8::from_le_bytes(first(bytes)?).into()),
        MysqlType::Short => Value::Int(i16::from_le_bytes(first(bytes)?).into()),
        MysqlType::Long => Value::Int(i32::from_le_bytes(first(bytes)?).into()),
        MysqlType::LongLong => Value::Int(i64::from_le_bytes(first(bytes)?)),
        MysqlType::UnsignedTiny => Value::UInt(u8::from_le_bytes(first(bytes)?).into()),
        MysqlType::UnsignedShort => Value::UInt(u16::from_le_bytes(first(bytes)?).into()),
        MysqlType::UnsignedLong => Value::UInt(u32::from_le_bytes(first(bytes)?).into()),
        MysqlType::UnsignedLongLong => Value::UInt(u64::from_le_bytes(first(bytes)?)),
        MysqlType::Float => Value::Float(f32::from_le_bytes(first(bytes)?).into()),
        MysqlType::Double => Value::Float(f64::from_le_bytes(first(bytes)?)),
        // The server sends decimals as text.
        MysqlType::Numeric => Value::Decimal(std::str::from_utf8(bytes)?.to_owned()),
        MysqlType::String | MysqlType::Enum | MysqlType::Set => {
            Value::Text(std::str::from_utf8(bytes)?.to_owned())
        }
        MysqlType::Date => {
            let date = <MysqlTime as FromSql<sql_types::Date, Mysql>>::from_sql(raw)?;
            Value::Date(format!(
                "{:04}-{:02}-{:02}",
                date.year, date.month, date.day
            ))
        }
        MysqlType::Time => {
            let time = <MysqlTime as FromSql<sql_types::Time, Mysql>>::from_sql(raw)?;
            Value::Time(time_text(time))
        }
        MysqlType::DateTime => {
            let at = <MysqlTime as FromSql<sql_types::Datetime, Mysql>>::from_sql(raw)?;
            Value::Timestamp(timestamp_text(at))
        }
        MysqlType::Timestamp => {
            let at = <MysqlTime as FromSql<sql_types::Timestamp, Mysql>>::from_sql(raw)?;
            Value::Timestamp(timestamp_text(at))
        }
        _ => Value::Bytes(bytes.to_vec()),
    })
}

/// The leading `N` bytes of a value.
fn first<const N: usize>(bytes: &[u8]) -> deserialize::Result<[u8; N]> {
    Ok(*bytes.first_chunk::<N>().ok_or("truncated number")?)
}

/// Renders `[-]HH:MM:SS[.ffffff]`. A MySQL `TIME` can exceed a day.
fn time_text(time: MysqlTime) -> String {
    let sign = if time.neg { "-" } else { "" };
    let hours = time.day * 24 + time.hour;

    let mut text = format!("{sign}{hours:02}:{:02}:{:02}", time.minute, time.second);
    if time.second_part != 0 {
        text.push_str(&format!(".{:06}", time.second_part));
    }

    text
}

/// Renders `YYYY-MM-DD HH:MM:SS[.ffffff]`.
fn timestamp_text(at: MysqlTime) -> String {
    let mut text = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        at.year, at.month, at.day, at.hour, at.minute, at.second
    );
    // Three digits when they are enough, as the SQLx executors print it.
    if at.second_part != 0 {
        if at.second_part.is_multiple_of(1000) {
            text.push_str(&format!(".{:03}", at.second_part / 1000));
        } else {
            text.push_str(&format!(".{:06}", at.second_part));
        }
    }

    text
}
