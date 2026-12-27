//! SQLite through SQLx.
//!
//! The executors are [`SqlitePool`](sqlx::SqlitePool), a pooled connection,
//! [`SqliteConnection`] and a SQLx transaction.
//!
//! # Parameters
//!
//! SQLite has five storage classes, so several [`Value`] variants share one.
//! Decimal, UUID, JSON and temporal values are stored as their text form. A
//! column with `NUMERIC` affinity (which includes `DECIMAL`) converts such text
//! into a number and can lose precision; declare it `TEXT` to keep every digit.
//! `UInt` and `BigInt` values must fit in a signed 64-bit integer.
//!
//! # Results
//!
//! Values are decoded by how they are stored. Columns declared `BOOLEAN`,
//! `DATE`, `TIME`, `DATETIME` or `TIMESTAMP` also produce the matching variant.
//! SQLx does not report other declared types, so UUID, JSON and decimal text
//! comes back as [`Value::Text`].

use std::sync::Arc;
use std::{future::Future, pin::Pin};

use sqlx::{
    Column, Row, Sqlite, SqliteConnection, TypeInfo, ValueRef,
    query::Query,
    sqlite::{SqliteArguments, SqliteRow},
};

use super::{
    SqlxError,
    lease::Lease,
    macros::{CREATE_MIGRATION_TABLE, SELECT_MIGRATIONS, executors},
};
use crate::adapter::columns::Columns;
use crate::interface::{ColumnInfo, DynamicRow, InsertResult, Statement, Value, ValueType};

// -------------------- Executors --------------------
//
// Generates the trait implementations. They call the functions in the next
// section.

impl Lease<Sqlite> for SqliteConnection {
    type Guard<'a> = &'a mut SqliteConnection;

    async fn lease(&mut self) -> Result<Self::Guard<'_>, sqlx::Error> {
        Ok(self)
    }
}

executors! {
    database: Sqlite,
    connection: SqliteConnection,
    target: crate::interface::Sqlite,
    placeholder: "?",
}

// -------------------- Execution: called by `executors!` --------------------
//
// `executors!` calls these four functions by name to implement the traits.

async fn fetch(
    connection: &mut SqliteConnection,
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

async fn run(connection: &mut SqliteConnection, statement: Statement) -> Result<u64, SqlxError> {
    let result = bind(&statement.sql, statement.parameters)?
        .execute(connection)
        .await?;

    Ok(result.rows_affected())
}

async fn insert(
    connection: &mut SqliteConnection,
    statement: Statement,
) -> Result<InsertResult, SqlxError> {
    // Clear the previous id, so that a statement which inserts nothing (an
    // upsert that only updates) reports none.
    {
        let mut handle = connection.lock_handle().await?;
        // SAFETY: the lock gives exclusive access to a live handle.
        unsafe {
            libsqlite3_sys::sqlite3_set_last_insert_rowid(handle.as_raw_handle().as_ptr(), 0);
        }
    }

    let result = bind(&statement.sql, statement.parameters)?
        .execute(connection)
        .await?;

    let id = result.last_insert_rowid();

    Ok(InsertResult {
        rows_affected: result.rows_affected(),
        last_insert_id: (result.rows_affected() > 0 && id != 0).then_some(id),
    })
}

/// Runs a script of any number of statements.
///
/// The future is boxed, with the `Send` bound stated, because the compiler
/// cannot prove it for SQLx's executor inside a generic `async fn`.
fn run_script<'a>(
    connection: &'a mut SqliteConnection,
    script: &'a str,
) -> BoxFuture<'a, Result<(), SqlxError>> {
    let execution = sqlx::Executor::execute(connection, sqlx::raw_sql(script));

    Box::pin(async move {
        execution.await?;

        Ok(())
    })
}

// -------------------- Parameter binding --------------------

type SqliteQuery<'q> = Query<'q, Sqlite, SqliteArguments<'q>>;

fn bind<'q>(sql: &'q str, parameters: Vec<Value>) -> Result<SqliteQuery<'q>, SqlxError> {
    let mut query = sqlx::query(sql);

    for value in parameters {
        query = match value {
            Value::Null(_) => query.bind(None::<i64>),
            Value::Bool(v) => query.bind(v),
            Value::Int(v) => query.bind(v),
            Value::UInt(v) => query.bind(signed(v)?),
            Value::BigInt(v) => query.bind(signed(v)?),
            Value::Float(v) => query.bind(v),
            Value::Bytes(v) => query.bind(v),
            Value::Text(v)
            | Value::Decimal(v)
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

fn signed(value: impl TryInto<i64>) -> Result<i64, SqlxError> {
    value.try_into().map_err(|_| {
        SqlxError::Unsupported("SQLite integers are limited to the signed 64-bit range".into())
    })
}

// -------------------- Row decoding --------------------

/// `previous` is the last row's columns, reused if this row's are the same.
fn decode_row(
    row: SqliteRow,
    previous: &mut Option<Arc<[ColumnInfo]>>,
) -> Result<DynamicRow, SqlxError> {
    let mut columns = Columns::like(previous.clone());
    let mut values = Vec::with_capacity(row.len());

    for (index, column) in row.columns().iter().enumerate() {
        let declared = column.type_info().name();

        let raw = row.try_get_raw(index)?;

        let value = if raw.is_null() {
            Value::Null(null_type(declared))
        } else {
            match raw.type_info().name() {
                "INTEGER" => match (declared, row.try_get_unchecked::<i64, _>(index)?) {
                    ("BOOLEAN", 0) => Value::Bool(false),
                    ("BOOLEAN", 1) => Value::Bool(true),
                    (_, number) => Value::Int(number),
                },
                "REAL" => Value::Float(row.try_get_unchecked(index)?),
                "BLOB" => Value::Bytes(row.try_get_unchecked(index)?),
                "TEXT" => {
                    let text: String = row.try_get_unchecked(index)?;
                    match declared {
                        "DATE" => Value::Date(text),
                        "TIME" => Value::Time(text),
                        "DATETIME" => Value::Timestamp(text),
                        _ => Value::Text(text),
                    }
                }
                other => {
                    return Err(SqlxError::Unsupported(format!(
                        "SQLite storage class `{other}` in column `{}`",
                        column.name()
                    )));
                }
            }
        };

        columns.push(column.name(), Some(declared));
        values.push(value);
    }

    let columns = columns.finish();
    *previous = Some(columns.clone());

    Ok(DynamicRow::from_shared(columns, values))
}

fn null_type(declared: &str) -> Option<ValueType> {
    Some(match declared {
        "BOOLEAN" => ValueType::Bool,
        "INTEGER" => ValueType::Int,
        "REAL" => ValueType::Float,
        "TEXT" => ValueType::Text,
        "BLOB" => ValueType::Bytes,
        "DATE" => ValueType::Date,
        "TIME" => ValueType::Time,
        "DATETIME" => ValueType::Timestamp,
        _ => return None,
    })
}

// -------------------- Helpers --------------------

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
