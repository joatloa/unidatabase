//! PostgreSQL through SQLx.
//!
//! The executors are [`PgPool`](sqlx::PgPool), a pooled connection,
//! [`PgConnection`] and a SQLx transaction.
//!
//! # Parameters
//!
//! PostgreSQL is strict about parameter types, so every [`Value`] variant is
//! bound as its own type: `Int` as `INT8`, `Text` as `TEXT`, `Decimal` as
//! `NUMERIC`, `Uuid` as `UUID`, `Json` as `JSONB` and so on. Text meant for
//! another type, such as an enum, needs a cast in the SQL (`$1::mood`). The same
//! applies to typed `NULL`s: a `NULL` of type `Text` is not accepted by an enum
//! column without a cast.
//!
//! An untyped `NULL` takes whatever type the server infers.
//!
//! SQLx caches prepared statements by their text alone, so one query run with
//! different parameter types would fail. A comment listing the parameter types
//! is therefore appended to every statement that has parameters, which gives
//! each combination its own prepared statement.
//!
//! # Results
//!
//! Booleans, integers, floats, text, bytes, `NUMERIC`, `UUID`, `JSON`,
//! `JSONB`, temporal types and enums are decoded. Other types, including
//! arrays, are an error; cast them to `TEXT` in the query.
//!
//! An insert never reports a row id. Use `RETURNING`.

use std::{future::Future, pin::Pin, str::FromStr};

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use sqlx::{
    Column, Database, Encode, PgConnection, Postgres, Row, Type, TypeInfo, ValueRef,
    encode::IsNull,
    postgres::{PgArguments, PgRow, PgTypeInfo, PgTypeKind},
    query::Query,
    types::{BigDecimal, JsonValue, Uuid},
};

use super::{
    SqlxError,
    lease::Lease,
    macros::{CREATE_MIGRATION_TABLE, SELECT_MIGRATIONS, executors},
};
use crate::interface::{ColumnInfo, DynamicRow, InsertResult, Statement, Value, ValueType};

impl Lease<Postgres> for PgConnection {
    type Guard<'a> = &'a mut PgConnection;

    async fn lease(&mut self) -> Result<Self::Guard<'_>, sqlx::Error> {
        Ok(self)
    }
}

executors! {
    database: Postgres,
    connection: PgConnection,
    target: crate::interface::Postgres,
    placeholder: "$1",
}

/// A `NULL` whose type the server is left to infer.
struct UntypedNull;

impl Type<Postgres> for UntypedNull {
    fn type_info() -> PgTypeInfo {
        PgTypeInfo::with_name("unknown")
    }
}

impl<'q> Encode<'q, Postgres> for UntypedNull {
    fn encode_by_ref(
        &self,
        _buffer: &mut <Postgres as Database>::ArgumentBuffer<'q>,
    ) -> Result<IsNull, Box<dyn std::error::Error + Send + Sync>> {
        Ok(IsNull::Yes)
    }
}

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
type PgQuery<'q> = Query<'q, Postgres, PgArguments>;

const DATE: &str = "%Y-%m-%d";
const TIME: &str = "%H:%M:%S%.f";
const TIMESTAMP: &str = "%Y-%m-%d %H:%M:%S%.f";
const TIMESTAMPTZ: &str = "%Y-%m-%d %H:%M:%S%.f%:z";

fn parsed<T, E: std::fmt::Display>(result: Result<T, E>, kind: &str) -> Result<T, SqlxError> {
    result.map_err(|error| SqlxError::Bind(format!("invalid {kind}: {error}")))
}

/// The statement text with its parameter types appended, see the module docs.
fn cache_key(statement: &Statement) -> String {
    let mut sql = statement.sql.clone();
    if statement.parameters.is_empty() {
        return sql;
    }
    sql.push_str("\n/*");
    for value in &statement.parameters {
        // One letter per type that `bind` can send.
        sql.push(match value.value_type() {
            None => '?',
            Some(ValueType::Bool) => 'b',
            Some(ValueType::Int) => 'i',
            // Sent as `INT8` when it fits and as `NUMERIC` when it does not.
            Some(ValueType::UInt | ValueType::BigInt) => match value {
                Value::UInt(v) if i64::try_from(*v).is_ok() => 'i',
                Value::BigInt(v) if i64::try_from(*v).is_ok() => 'i',
                _ => 'n',
            },
            Some(ValueType::Decimal) => 'n',
            Some(ValueType::Float) => 'f',
            Some(ValueType::Text) => 's',
            Some(ValueType::Bytes) => 'y',
            Some(ValueType::Uuid) => 'u',
            Some(ValueType::Json) => 'j',
            Some(ValueType::Date) => 'd',
            Some(ValueType::Time) => 't',
            Some(ValueType::Timestamp) => 'm',
            Some(ValueType::TimestampTz) => 'z',
        });
    }
    sql.push_str("*/");
    sql
}

fn bind<'q>(sql: &'q str, parameters: Vec<Value>) -> Result<PgQuery<'q>, SqlxError> {
    let mut query = sqlx::query(sql);
    for value in parameters {
        query = match value {
            Value::Null(kind) => bind_null(query, kind),
            Value::Bool(v) => query.bind(v),
            Value::Int(v) => query.bind(v),
            // PostgreSQL has no unsigned or 128-bit integers, only `NUMERIC`.
            Value::UInt(v) => match i64::try_from(v) {
                Ok(v) => query.bind(v),
                Err(_) => query.bind(BigDecimal::from(v)),
            },
            Value::BigInt(v) => match i64::try_from(v) {
                Ok(v) => query.bind(v),
                Err(_) => query.bind(parsed(BigDecimal::from_str(&v.to_string()), "integer")?),
            },
            Value::Float(v) => query.bind(v),
            Value::Text(v) => query.bind(v),
            Value::Bytes(v) => query.bind(v),
            Value::Decimal(v) => query.bind(parsed(BigDecimal::from_str(&v), "decimal")?),
            Value::Uuid(v) => query.bind(parsed(Uuid::parse_str(&v), "UUID")?),
            Value::Json(v) => query.bind(parsed(JsonValue::from_str(&v), "JSON")?),
            Value::Date(v) => query.bind(parsed(NaiveDate::parse_from_str(&v, DATE), "date")?),
            Value::Time(v) => query.bind(parsed(NaiveTime::parse_from_str(&v, TIME), "time")?),
            Value::Timestamp(v) => query.bind(parsed(
                NaiveDateTime::parse_from_str(&v, TIMESTAMP),
                "timestamp",
            )?),
            Value::TimestampTz(v) => query.bind(
                parsed(
                    DateTime::parse_from_str(&v, TIMESTAMPTZ),
                    "timestamp with time zone",
                )?
                .with_timezone(&Utc),
            ),
        };
    }
    Ok(query)
}

fn bind_null(query: PgQuery<'_>, kind: Option<ValueType>) -> PgQuery<'_> {
    let Some(kind) = kind else {
        return query.bind(UntypedNull);
    };
    match kind {
        ValueType::Bool => query.bind(None::<bool>),
        ValueType::Int => query.bind(None::<i64>),
        ValueType::UInt | ValueType::BigInt | ValueType::Decimal => query.bind(None::<BigDecimal>),
        ValueType::Float => query.bind(None::<f64>),
        ValueType::Text => query.bind(None::<String>),
        ValueType::Bytes => query.bind(None::<Vec<u8>>),
        ValueType::Uuid => query.bind(None::<Uuid>),
        ValueType::Json => query.bind(None::<JsonValue>),
        ValueType::Date => query.bind(None::<NaiveDate>),
        ValueType::Time => query.bind(None::<NaiveTime>),
        ValueType::Timestamp => query.bind(None::<NaiveDateTime>),
        ValueType::TimestampTz => query.bind(None::<DateTime<Utc>>),
    }
}

fn null_type(type_name: &str) -> Option<ValueType> {
    Some(match type_name {
        "BOOL" => ValueType::Bool,
        "INT2" | "INT4" | "INT8" => ValueType::Int,
        "FLOAT4" | "FLOAT8" => ValueType::Float,
        "TEXT" | "VARCHAR" | "CHAR" | "NAME" => ValueType::Text,
        "BYTEA" => ValueType::Bytes,
        "NUMERIC" => ValueType::Decimal,
        "UUID" => ValueType::Uuid,
        "JSON" | "JSONB" => ValueType::Json,
        "DATE" => ValueType::Date,
        "TIME" => ValueType::Time,
        "TIMESTAMP" => ValueType::Timestamp,
        "TIMESTAMPTZ" => ValueType::TimestampTz,
        _ => return None,
    })
}

fn decode_value(row: &PgRow, index: usize) -> Result<Value, SqlxError> {
    let column = &row.columns()[index];
    let type_name = column.type_info().name();
    let raw = row.try_get_raw(index)?;
    if raw.is_null() {
        return Ok(Value::Null(null_type(type_name)));
    }
    Ok(match type_name {
        "BOOL" => Value::Bool(row.try_get(index)?),
        "INT2" => Value::Int(row.try_get::<i16, _>(index)?.into()),
        "INT4" => Value::Int(row.try_get::<i32, _>(index)?.into()),
        "INT8" => Value::Int(row.try_get(index)?),
        "FLOAT4" => Value::Float(row.try_get::<f32, _>(index)?.into()),
        "FLOAT8" => Value::Float(row.try_get(index)?),
        "BYTEA" => Value::Bytes(row.try_get(index)?),
        "TEXT" | "VARCHAR" | "CHAR" | "NAME" => Value::Text(row.try_get_unchecked(index)?),
        // SQLx drops the display scale when decoding, so read it directly.
        "NUMERIC" => Value::Decimal(numeric_text(raw.as_bytes().map_err(sqlx::Error::Decode)?)?),
        "UUID" => Value::Uuid(row.try_get::<Uuid, _>(index)?.to_string()),
        // Read the server's text directly, so that key order and large
        // numbers survive. Binary `JSONB` starts with a version byte.
        "JSON" | "JSONB" => {
            let bytes = raw.as_bytes().map_err(sqlx::Error::Decode)?;
            let skip = usize::from(type_name == "JSONB");
            let text = std::str::from_utf8(&bytes[skip..])
                .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
            Value::Json(text.to_owned())
        }
        "DATE" => Value::Date(row.try_get::<NaiveDate, _>(index)?.to_string()),
        "TIME" => Value::Time(row.try_get::<NaiveTime, _>(index)?.to_string()),
        "TIMESTAMP" => Value::Timestamp(
            row.try_get::<NaiveDateTime, _>(index)?
                .format(TIMESTAMP)
                .to_string(),
        ),
        "TIMESTAMPTZ" => Value::TimestampTz(
            row.try_get::<DateTime<Utc>, _>(index)?
                .format("%Y-%m-%d %H:%M:%S%.f+00:00")
                .to_string(),
        ),
        "VOID" => Value::Null(None),
        _ if matches!(column.type_info().kind(), PgTypeKind::Enum(_)) => {
            Value::Text(row.try_get_unchecked(index)?)
        }
        other => {
            return Err(SqlxError::Unsupported(format!(
                "PostgreSQL type `{other}` in column `{}`",
                column.name()
            )));
        }
    })
}

/// Renders a binary `NUMERIC` as the server would: a header of digit count,
/// weight, sign and scale, followed by base-10000 digits.
fn numeric_text(bytes: &[u8]) -> Result<String, SqlxError> {
    let words: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes(*pair))
        .collect();
    let [count, weight, sign, scale, digits @ ..] = words.as_slice() else {
        return Err(SqlxError::Unsupported("truncated NUMERIC value".into()));
    };
    let mut text = match *sign {
        0x0000 => String::new(),
        0x4000 => "-".to_owned(),
        0xC000 => return Ok("NaN".to_owned()),
        0xD000 => return Ok("Infinity".to_owned()),
        0xF000 => return Ok("-Infinity".to_owned()),
        other => {
            return Err(SqlxError::Unsupported(format!("NUMERIC sign {other:#x}")));
        }
    };
    let weight = i32::from(weight.cast_signed());
    let digit = |position: i32| {
        usize::try_from(position)
            .ok()
            .filter(|&index| index < usize::from(*count))
            .and_then(|index| digits.get(index))
            .copied()
            .unwrap_or(0)
    };

    if weight < 0 {
        text.push('0');
    } else {
        text.push_str(&digit(0).to_string());
        for position in 1..=weight {
            text.push_str(&format!("{:04}", digit(position)));
        }
    }

    let scale = usize::from(*scale);
    if scale > 0 {
        let mut fraction = String::with_capacity(scale + 3);
        let mut position = weight + 1;
        while fraction.len() < scale {
            fraction.push_str(&format!("{:04}", digit(position)));
            position += 1;
        }
        fraction.truncate(scale);
        text.push('.');
        text.push_str(&fraction);
    }
    Ok(text)
}

fn decode_row(row: PgRow) -> Result<DynamicRow, SqlxError> {
    let mut columns = Vec::with_capacity(row.len());
    let mut values = Vec::with_capacity(row.len());
    for (index, column) in row.columns().iter().enumerate() {
        columns.push(ColumnInfo {
            name: column.name().to_owned(),
            type_name: Some(column.type_info().name().to_owned()),
            nullable: None,
        });
        values.push(decode_value(&row, index)?);
    }
    Ok(DynamicRow::new(columns, values))
}

async fn fetch(
    connection: &mut PgConnection,
    statement: Statement,
) -> Result<Vec<DynamicRow>, SqlxError> {
    let sql = cache_key(&statement);
    let rows = bind(&sql, statement.parameters)?
        .fetch_all(connection)
        .await?;
    rows.into_iter().map(decode_row).collect()
}

async fn run(connection: &mut PgConnection, statement: Statement) -> Result<u64, SqlxError> {
    let sql = cache_key(&statement);
    let result = bind(&sql, statement.parameters)?
        .execute(connection)
        .await?;
    Ok(result.rows_affected())
}

async fn insert(
    connection: &mut PgConnection,
    statement: Statement,
) -> Result<InsertResult, SqlxError> {
    Ok(InsertResult {
        rows_affected: run(connection, statement).await?,
        last_insert_id: None,
    })
}

/// Runs a script of any number of statements.
///
/// The future is boxed, with the `Send` bound stated, because the compiler
/// cannot prove it for SQLx's executor inside a generic `async fn`.
fn run_script<'a>(
    connection: &'a mut PgConnection,
    script: &'a str,
) -> BoxFuture<'a, Result<(), SqlxError>> {
    let execution = sqlx::Executor::execute(connection, sqlx::raw_sql(script));
    Box::pin(async move {
        execution.await?;
        Ok(())
    })
}
