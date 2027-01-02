//! PostgreSQL through Diesel Async.
//!
//! # Parameters
//!
//! PostgreSQL is strict about parameter types, so every [`Value`] variant is
//! bound as its own type: `Int` as `INT8`, `Text` as `TEXT`, `Decimal` as
//! `NUMERIC`, `Uuid` as `UUID`, `Json` as `JSONB` and so on. Text meant for
//! another type, such as an enum, needs a cast in the SQL (`$1::mood`).
//! An untyped `NULL` takes whatever type the server infers.
//!
//! # Results
//!
//! Booleans, integers, floats, text, bytes, `NUMERIC`, `UUID`, `JSON`, `JSONB`
//! and temporal types are decoded. Other types, including arrays and enums, are
//! an error; cast them to `TEXT` in the query. A `NULL` comes back untyped.
//!
//! An insert never reports a row id. Use `RETURNING`.

use async_stream::try_stream;
use futures_core::Stream;
use std::{io::Write, str::FromStr};

use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use diesel::{
    QueryableByName,
    deserialize::{self, FromSql},
    pg::{Pg, PgValue},
    query_builder::{BoxedSqlQuery, SqlQuery},
    row::{Field, NamedRow, Row},
    serialize::{self, IsNull, Output, ToSql},
    sql_types::{self, BigInt, Binary, Bool, Double, Jsonb, Nullable, Numeric, SqlType, Text},
};
use diesel_async::{
    AsyncConnection, AsyncPgConnection, RunQueryDsl, SimpleAsyncConnection, TransactionManager,
    pooled_connection::deadpool::Pool,
};
use uuid::Uuid;

use super::{DieselError, lease::Lease, macros::executors, row::RawRow};
use crate::adapter::{
    migrations::{self, MigrationConnection},
    numeric::numeric_text,
    session::{Discard, Session},
};
use crate::interface::{DynamicRow, Statement, TransactionOptions, Value, ValueType};

/// A PostgreSQL connection.
pub type PgConnection = AsyncPgConnection;
/// A `deadpool` pool of [`PgConnection`]s.
pub type PgPool = Pool<PgConnection>;

// -------------------- Executors --------------------
//
// Generates the trait implementations. They call the functions in the next
// section.

executors! {
    connection: PgConnection,
    target: crate::interface::Postgres,
}

// -------------------- Execution: called by `executors!` --------------------
//
// `executors!` calls these functions by name to implement the traits.

async fn fetch(
    connection: &mut PgConnection,
    statement: Statement,
) -> Result<Vec<DynamicRow>, DieselError> {
    let rows: Vec<RawRow> = bind(statement)?.load(connection).await?;

    rows.into_iter().map(RawRow::finish).collect()
}

/// Like [`fetch`], but reads the rows as they arrive.
fn rows(
    connection: &mut PgConnection,
    statement: Statement,
) -> impl Stream<Item = Result<DynamicRow, DieselError>> + Send {
    try_stream! {
        for await row in bind(statement)?.load_stream::<RawRow>(connection).await? {
            yield row?.finish()?;
        }
    }
}

async fn run(connection: &mut PgConnection, statement: Statement) -> Result<u64, DieselError> {
    let rows_affected = bind(statement)?.execute(connection).await?;

    Ok(rows_affected as u64)
}

async fn begin(
    connection: &mut PgConnection,
    options: TransactionOptions,
) -> Result<(), DieselError> {
    type Manager = <PgConnection as AsyncConnection>::TransactionManager;

    if options.is_read_only() {
        match Manager::begin_transaction_sql(connection, "BEGIN READ ONLY").await {
            // Only a savepoint is possible.
            Err(diesel::result::Error::AlreadyInTransaction) => {}
            outcome => return Ok(outcome?),
        }
    }

    Ok(Manager::begin_transaction(connection).await?)
}

impl MigrationConnection for PgConnection {
    async fn run_script<'a>(&'a mut self, script: &'a str) -> Result<(), DieselError> {
        self.batch_execute(script).await?;

        Ok(())
    }
}

// -------------------- Parameter binding --------------------

type PgQuery = BoxedSqlQuery<'static, Pg, SqlQuery>;

const DATE: &str = "%Y-%m-%d";
const TIME: &str = "%H:%M:%S%.f";
const TIMESTAMP: &str = "%Y-%m-%d %H:%M:%S%.f";
const TIMESTAMPTZ: &str = "%Y-%m-%d %H:%M:%S%.f%:z";

/// The SQL type of a parameter whose type the server is left to infer (OID 0).
#[derive(Debug, Clone, Copy, SqlType)]
#[diesel(postgres_type(oid = 0, array_oid = 0))]
struct Unknown;

/// A `NULL` of an inferred type.
#[derive(Debug)]
struct UntypedNull;

impl ToSql<Unknown, Pg> for UntypedNull {
    fn to_sql<'b>(&'b self, _out: &mut Output<'b, '_, Pg>) -> serialize::Result {
        Ok(IsNull::Yes)
    }
}

/// JSON text sent as it is, so that key order and large numbers survive.
#[derive(Debug)]
struct JsonText(String);

impl ToSql<Jsonb, Pg> for JsonText {
    fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
        // Binary `JSONB` starts with a version byte.
        out.write_all(&[1])?;
        out.write_all(self.0.as_bytes())?;

        Ok(IsNull::No)
    }
}

fn bind(statement: Statement) -> Result<PgQuery, DieselError> {
    let mut query = diesel::sql_query(statement.sql).into_boxed::<Pg>();

    for value in statement.parameters {
        query = match value {
            Value::Null(kind) => bind_null(query, kind),
            Value::Bool(v) => query.bind::<Bool, _>(v),
            Value::Int(v) => query.bind::<BigInt, _>(v),
            // PostgreSQL has no unsigned or 128-bit integers, only `NUMERIC`.
            Value::UInt(v) => match i64::try_from(v) {
                Ok(v) => query.bind::<BigInt, _>(v),
                Err(_) => query.bind::<Numeric, _>(BigDecimal::from(v)),
            },
            Value::BigInt(v) => match i64::try_from(v) {
                Ok(v) => query.bind::<BigInt, _>(v),
                Err(_) => query.bind::<Numeric, _>(decimal(&v.to_string())?),
            },
            Value::Float(v) => query.bind::<Double, _>(v),
            Value::Text(v) => query.bind::<Text, _>(v),
            Value::Bytes(v) => query.bind::<Binary, _>(v),
            Value::Decimal(v) => query.bind::<Numeric, _>(decimal(&v)?),
            Value::Uuid(v) => {
                query.bind::<sql_types::Uuid, _>(parsed(Uuid::parse_str(&v), "UUID")?)
            }
            Value::Json(v) => {
                // Reject bad text here, with the same error kind as other types.
                parsed(serde_json::from_str::<serde::de::IgnoredAny>(&v), "JSON")?;
                query.bind::<Jsonb, _>(JsonText(v))
            }
            Value::Date(v) => query
                .bind::<sql_types::Date, _>(parsed(NaiveDate::parse_from_str(&v, DATE), "date")?),
            Value::Time(v) => query
                .bind::<sql_types::Time, _>(parsed(NaiveTime::parse_from_str(&v, TIME), "time")?),
            Value::Timestamp(v) => query.bind::<sql_types::Timestamp, _>(parsed(
                NaiveDateTime::parse_from_str(&v, TIMESTAMP),
                "timestamp",
            )?),
            Value::TimestampTz(v) => query.bind::<sql_types::Timestamptz, _>(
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

fn bind_null(query: PgQuery, kind: Option<ValueType>) -> PgQuery {
    let Some(kind) = kind else {
        return query.bind::<Unknown, _>(UntypedNull);
    };

    match kind {
        ValueType::Bool => query.bind::<Nullable<Bool>, _>(None::<bool>),
        ValueType::Int => query.bind::<Nullable<BigInt>, _>(None::<i64>),
        ValueType::UInt | ValueType::BigInt | ValueType::Decimal => {
            query.bind::<Nullable<Numeric>, _>(None::<BigDecimal>)
        }
        ValueType::Float => query.bind::<Nullable<Double>, _>(None::<f64>),
        ValueType::Text => query.bind::<Nullable<Text>, _>(None::<String>),
        ValueType::Bytes => query.bind::<Nullable<Binary>, _>(None::<Vec<u8>>),
        ValueType::Uuid => query.bind::<Nullable<sql_types::Uuid>, _>(None::<Uuid>),
        ValueType::Json => query.bind::<Nullable<Jsonb>, _>(None::<JsonText>),
        ValueType::Date => query.bind::<Nullable<sql_types::Date>, _>(None::<NaiveDate>),
        ValueType::Time => query.bind::<Nullable<sql_types::Time>, _>(None::<NaiveTime>),
        ValueType::Timestamp => {
            query.bind::<Nullable<sql_types::Timestamp>, _>(None::<NaiveDateTime>)
        }
        ValueType::TimestampTz => {
            query.bind::<Nullable<sql_types::Timestamptz>, _>(None::<DateTime<Utc>>)
        }
    }
}

fn decimal(text: &str) -> Result<BigDecimal, DieselError> {
    parsed(BigDecimal::from_str(text), "decimal")
}

fn parsed<T, E: std::fmt::Display>(result: Result<T, E>, kind: &str) -> Result<T, DieselError> {
    result.map_err(|error| DieselError::Bind(format!("invalid {kind}: {error}")))
}

// -------------------- Row decoding --------------------

impl QueryableByName<Pg> for RawRow {
    fn build<'a>(row: &impl NamedRow<'a, Pg>) -> deserialize::Result<Self> {
        let mut decoded = RawRow::with_capacity(Row::field_count(row));

        for index in 0..Row::field_count(row) {
            let field = Row::get(row, index).ok_or("missing column")?;

            match field.value() {
                None => decoded.push(field.field_name(), None, Ok(Value::Null(None))),
                Some(raw) => {
                    let oid = raw.get_oid().get();
                    let value = match type_name(oid) {
                        Some(name) => Ok(decode_value(name, raw)?),
                        None => Err(format!("PostgreSQL type with OID {oid}")),
                    };
                    decoded.push(field.field_name(), type_name(oid), value);
                }
            }
        }

        Ok(decoded)
    }
}

/// The names of the built-in types this adapter decodes.
fn type_name(oid: u32) -> Option<&'static str> {
    Some(match oid {
        16 => "BOOL",
        17 => "BYTEA",
        19 => "NAME",
        20 => "INT8",
        21 => "INT2",
        23 => "INT4",
        25 => "TEXT",
        114 => "JSON",
        700 => "FLOAT4",
        701 => "FLOAT8",
        1042 => "CHAR",
        1043 => "VARCHAR",
        1082 => "DATE",
        1083 => "TIME",
        1114 => "TIMESTAMP",
        1184 => "TIMESTAMPTZ",
        1700 => "NUMERIC",
        2278 => "VOID",
        2950 => "UUID",
        3802 => "JSONB",
        _ => return None,
    })
}

fn decode_value(type_name: &str, raw: PgValue<'_>) -> deserialize::Result<Value> {
    let bytes = raw.as_bytes();

    Ok(match type_name {
        "BOOL" => Value::Bool(bytes != [0]),
        "INT2" => Value::Int(i16::from_be_bytes(bytes.try_into()?).into()),
        "INT4" => Value::Int(i32::from_be_bytes(bytes.try_into()?).into()),
        "INT8" => Value::Int(i64::from_be_bytes(bytes.try_into()?)),
        "FLOAT4" => Value::Float(f32::from_be_bytes(bytes.try_into()?).into()),
        "FLOAT8" => Value::Float(f64::from_be_bytes(bytes.try_into()?)),
        "BYTEA" => Value::Bytes(bytes.to_vec()),
        "TEXT" | "VARCHAR" | "CHAR" | "NAME" => Value::Text(std::str::from_utf8(bytes)?.to_owned()),
        "NUMERIC" => Value::Decimal(numeric_text(bytes)?),
        "UUID" => Value::Uuid(Uuid::from_slice(bytes)?.to_string()),
        "JSON" => Value::Json(std::str::from_utf8(bytes)?.to_owned()),
        // Skip the version byte of binary `JSONB`.
        "JSONB" => Value::Json(std::str::from_utf8(bytes.get(1..).unwrap_or_default())?.to_owned()),
        "DATE" => {
            let date = <NaiveDate as FromSql<sql_types::Date, Pg>>::from_sql(raw)?;
            Value::Date(date.to_string())
        }
        "TIME" => {
            let time = <NaiveTime as FromSql<sql_types::Time, Pg>>::from_sql(raw)?;
            Value::Time(time.to_string())
        }
        "TIMESTAMP" => {
            let at = <NaiveDateTime as FromSql<sql_types::Timestamp, Pg>>::from_sql(raw)?;
            Value::Timestamp(at.format(TIMESTAMP).to_string())
        }
        "TIMESTAMPTZ" => {
            let at = <DateTime<Utc> as FromSql<sql_types::Timestamptz, Pg>>::from_sql(raw)?;
            Value::TimestampTz(at.format("%Y-%m-%d %H:%M:%S%.f+00:00").to_string())
        }
        _ => Value::Null(None),
    })
}
