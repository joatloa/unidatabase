//! MySQL through SQLx.
//!
//! The executors are [`MySqlPool`](sqlx::MySqlPool), a pooled connection,
//! [`MySqlConnection`] and a SQLx transaction.
//!
//! # Parameters
//!
//! `Decimal` values are bound as decimals. UUID, JSON and temporal values are
//! bound as their text form, which MySQL converts to the column's type; store
//! UUIDs in `CHAR(36)`.
//!
//! # Results
//!
//! `TINYINT(1)` is decoded as a boolean. `TIMESTAMP` is read in the session
//! time zone (UTC unless the connection options change it) and decoded without
//! one. Spatial types are an error.
//!
//! # Schema changes
//!
//! MySQL commits implicitly on schema changes, so neither a transaction nor a
//! failed migration can undo them.

use std::sync::Arc;
use std::{future::Future, pin::Pin, str::FromStr};

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use sqlx::{
    Column, Connection, MySql, MySqlConnection, Row, TypeInfo, ValueRef,
    mysql::{MySqlArguments, MySqlRow, types::MySqlTime},
    query::Query,
    types::BigDecimal,
};

use super::{
    SqlxError,
    lease::Lease,
    macros::{CREATE_MIGRATION_TABLE, SELECT_MIGRATIONS, executors, is_recorded},
};
use crate::adapter::columns::Columns;
use crate::interface::{ColumnInfo, DynamicRow, Migration, Statement, Value, ValueType};

// -------------------- Executors --------------------
//
// Generates the trait implementations. They call the functions in the next
// section.

impl Lease<MySql> for MySqlConnection {
    type Guard<'a> = &'a mut MySqlConnection;

    async fn lease(&mut self) -> Result<Self::Guard<'_>, sqlx::Error> {
        Ok(self)
    }
}

executors! {
    database: MySql,
    connection: MySqlConnection,
    target: crate::interface::MySql,
    placeholder: "?",
}

// -------------------- Execution: called by `executors!` --------------------
//
// `executors!` calls these three functions by name to implement the traits.

async fn fetch(
    connection: &mut MySqlConnection,
    statement: Statement,
) -> Result<Vec<DynamicRow>, SqlxError> {
    let rows = bind(&statement.sql, statement.parameters)?
        .fetch_all(connection)
        .await?;

    let mut columns = None;
    rows.into_iter()
        .map(|row| decode_row(row, &mut columns))
        .collect()
}

async fn run(connection: &mut MySqlConnection, statement: Statement) -> Result<u64, SqlxError> {
    let result = bind(&statement.sql, statement.parameters)?
        .execute(connection)
        .await?;

    Ok(result.rows_affected())
}

/// Runs a script of any number of statements.
///
/// The future is boxed, with the `Send` bound stated, because the compiler
/// cannot prove it for SQLx's executor inside a generic `async fn`.
fn run_script<'a>(
    connection: &'a mut MySqlConnection,
    script: &'a str,
) -> BoxFuture<'a, Result<(), SqlxError>> {
    let execution = sqlx::Executor::execute(connection, sqlx::raw_sql(script));

    Box::pin(async move {
        execution.await?;

        Ok(())
    })
}

// -------------------- Migrations --------------------

/// Named after the database, since MySQL's named locks are server-wide.
const LOCK_NAME: &str = "CONCAT('unidatabase:', MD5(DATABASE()))";

fn create_migration_table(
    connection: &mut MySqlConnection,
) -> BoxFuture<'_, Result<(), SqlxError>> {
    Box::pin(async move {
        run(connection, CREATE_MIGRATION_TABLE.into()).await?;

        Ok(())
    })
}

/// Schema changes commit implicitly, so the lock belongs to the session.
fn migrate<'a>(
    connection: &'a mut MySqlConnection,
    migrations: &'a [Migration],
) -> BoxFuture<'a, Result<(), SqlxError>> {
    Box::pin(async move {
        let lock = format!("SELECT GET_LOCK({LOCK_NAME}, 60)");
        let acquired = fetch(connection, lock.into()).await?;
        if acquired.first().and_then(|row| row.values().first()) != Some(&Value::Int(1)) {
            return Err(
                sqlx::Error::Protocol("timed out waiting for the migration lock".into()).into(),
            );
        }

        let outcome = apply_all(connection, migrations).await;

        let release = format!("SELECT RELEASE_LOCK({LOCK_NAME})");
        let released = fetch(connection, release.into()).await;
        outcome?;
        released?;

        Ok(())
    })
}

async fn apply_all(
    connection: &mut MySqlConnection,
    migrations: &[Migration],
) -> Result<(), SqlxError> {
    create_migration_table(connection).await?;

    for migration in migrations {
        let mut transaction = Connection::begin(&mut *connection).await?;
        apply_unrecorded(&mut transaction, migration).await?;
        transaction.commit().await?;
    }

    Ok(())
}

/// Runs one migration and records it, unless it is already recorded.
async fn apply_unrecorded(
    connection: &mut MySqlConnection,
    migration: &Migration,
) -> Result<(), SqlxError> {
    let applied = fetch(connection, SELECT_MIGRATIONS.into()).await?;
    if is_recorded(&applied, &migration.id) {
        return Ok(());
    }
    if !migration.up.trim().is_empty() {
        run_script(connection, &migration.up).await?;
    }
    let record = Statement::new(
        "INSERT INTO __unidatabase_migrations (id) VALUES (?)",
        crate::params![migration.id.as_str()],
    );
    run(connection, record).await?;

    Ok(())
}

// -------------------- Parameter binding --------------------

type MySqlQuery<'q> = Query<'q, MySql, MySqlArguments>;

fn bind<'q>(sql: &'q str, parameters: Vec<Value>) -> Result<MySqlQuery<'q>, SqlxError> {
    let mut query = sqlx::query(sql);

    for value in parameters {
        query = match value {
            Value::Null(_) => query.bind(None::<i64>),
            Value::Bool(v) => query.bind(v),
            Value::Int(v) => query.bind(v),
            Value::UInt(v) => query.bind(v),
            Value::BigInt(v) => query.bind(decimal(&v.to_string())?),
            Value::Float(v) => query.bind(v),
            Value::Bytes(v) => query.bind(v),
            Value::Decimal(v) => query.bind(decimal(&v)?),
            Value::Text(v)
            | Value::Uuid(v)
            | Value::Json(v)
            | Value::Date(v)
            | Value::Time(v)
            | Value::Timestamp(v)
            | Value::TimestampTz(v) => query.bind(v),
        };
    }

    Ok(query)
}

fn decimal(text: &str) -> Result<BigDecimal, SqlxError> {
    BigDecimal::from_str(text).map_err(|error| SqlxError::Bind(format!("invalid decimal: {error}")))
}

// -------------------- Row decoding --------------------

/// `previous` is the last row's columns, reused if this row's are the same.
fn decode_row(
    row: MySqlRow,
    previous: &mut Option<Arc<[ColumnInfo]>>,
) -> Result<DynamicRow, SqlxError> {
    let mut columns = Columns::like(previous.clone());
    let mut values = Vec::with_capacity(row.len());

    for (index, column) in row.columns().iter().enumerate() {
        columns.push(column.name(), Some(column.type_info().name()));
        values.push(decode_value(&row, index)?);
    }

    let columns = columns.finish();
    *previous = Some(columns.clone());

    Ok(DynamicRow::from_shared(columns, values))
}

fn decode_value(row: &MySqlRow, index: usize) -> Result<Value, SqlxError> {
    let column = &row.columns()[index];
    let type_name = column.type_info().name();

    if row.try_get_raw(index)?.is_null() {
        return Ok(Value::Null(null_type(type_name)));
    }

    Ok(match null_type(type_name) {
        Some(ValueType::Bool) => Value::Bool(row.try_get(index)?),
        Some(ValueType::Int) if type_name == "YEAR" => {
            Value::Int(row.try_get_unchecked::<u16, _>(index)?.into())
        }
        Some(ValueType::Int) => Value::Int(row.try_get(index)?),
        Some(ValueType::UInt) => Value::UInt(row.try_get(index)?),
        Some(ValueType::Float) if type_name == "FLOAT" => {
            Value::Float(row.try_get::<f32, _>(index)?.into())
        }
        Some(ValueType::Float) => Value::Float(row.try_get(index)?),
        Some(ValueType::Text) => Value::Text(row.try_get_unchecked(index)?),
        Some(ValueType::Bytes) => Value::Bytes(row.try_get_unchecked(index)?),
        Some(ValueType::Decimal) => {
            Value::Decimal(row.try_get::<BigDecimal, _>(index)?.to_plain_string())
        }
        // Read the server's text directly, so that large numbers survive.
        Some(ValueType::Json) => Value::Json(row.try_get_unchecked(index)?),
        Some(ValueType::Date) => Value::Date(row.try_get::<NaiveDate, _>(index)?.to_string()),
        // A MySQL `TIME` is a duration: it can be negative or exceed a day.
        Some(ValueType::Time) => Value::Time(time_text(row.try_get(index)?)),
        Some(ValueType::Timestamp) if type_name == "TIMESTAMP" => Value::Timestamp(
            row.try_get::<DateTime<Utc>, _>(index)?
                .format(TIMESTAMP)
                .to_string(),
        ),
        Some(ValueType::Timestamp) => Value::Timestamp(
            row.try_get::<NaiveDateTime, _>(index)?
                .format(TIMESTAMP)
                .to_string(),
        ),
        _ => {
            return Err(SqlxError::Unsupported(format!(
                "MySQL type `{type_name}` in column `{}`",
                column.name()
            )));
        }
    })
}

fn null_type(type_name: &str) -> Option<ValueType> {
    Some(match type_name {
        "BOOLEAN" => ValueType::Bool,
        "TINYINT" | "SMALLINT" | "MEDIUMINT" | "INT" | "BIGINT" | "YEAR" => ValueType::Int,
        "TINYINT UNSIGNED" | "SMALLINT UNSIGNED" | "MEDIUMINT UNSIGNED" | "INT UNSIGNED"
        | "BIGINT UNSIGNED" => ValueType::UInt,
        "FLOAT" | "DOUBLE" => ValueType::Float,
        "CHAR" | "VARCHAR" | "TINYTEXT" | "TEXT" | "MEDIUMTEXT" | "LONGTEXT" | "ENUM" | "SET" => {
            ValueType::Text
        }
        "BINARY" | "VARBINARY" | "TINYBLOB" | "BLOB" | "MEDIUMBLOB" | "LONGBLOB" | "BIT" => {
            ValueType::Bytes
        }
        "DECIMAL" => ValueType::Decimal,
        "JSON" => ValueType::Json,
        "DATE" => ValueType::Date,
        "TIME" => ValueType::Time,
        "DATETIME" | "TIMESTAMP" => ValueType::Timestamp,
        _ => return None,
    })
}

/// Renders `[-]HH:MM:SS[.ffffff]`.
fn time_text(time: MySqlTime) -> String {
    let sign = if time.sign().is_negative() { "-" } else { "" };

    let mut text = format!(
        "{sign}{:02}:{:02}:{:02}",
        time.hours(),
        time.minutes(),
        time.seconds()
    );

    if time.microseconds() != 0 {
        text.push_str(&format!(".{:06}", time.microseconds()));
    }
    text
}

// -------------------- Helpers --------------------

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

const TIMESTAMP: &str = "%Y-%m-%d %H:%M:%S%.f";
