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

use async_stream::try_stream;
use futures_core::Stream;
use std::sync::Arc;
use std::{future::Future, pin::Pin};

use sqlx::{
    Column, Connection, Row, Sqlite, SqliteConnection, Transaction, TypeInfo, ValueRef,
    query::Query,
    sqlite::{SqliteArguments, SqliteRow},
};

use super::{SqlxError, lease::Lease, macros::executors};
use crate::adapter::{
    columns::Columns,
    migrations::{self, MigrationConnection},
    session::Session,
};
use crate::interface::{ColumnInfo, DynamicRow, Statement, TransactionOptions, Value, ValueType};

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
}

// -------------------- Execution: called by `executors!` --------------------
//
// `executors!` calls these functions by name to implement the traits.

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

/// Like [`fetch`], but reads the rows as they arrive.
fn rows(
    connection: &mut SqliteConnection,
    statement: Statement,
) -> impl Stream<Item = Result<DynamicRow, SqlxError>> + Send {
    try_stream! {
        let query = bind(&statement.sql, statement.parameters)?;

        let mut columns = None;
        for await row in query.fetch(connection) {
            yield decode_row(row?, &mut columns)?;
        }
    }
}

async fn run(connection: &mut SqliteConnection, statement: Statement) -> Result<u64, SqlxError> {
    let result = bind(&statement.sql, statement.parameters)?
        .execute(connection)
        .await?;

    Ok(result.rows_affected())
}

/// Takes the write lock at once, unless the transaction only reads. A plain
/// `BEGIN` starts as a reader, and SQLite refuses to turn a reader into a writer
/// once another connection has written, whatever the busy timeout.
fn begin(
    connection: &mut SqliteConnection,
    options: TransactionOptions,
) -> BoxFuture<'_, Result<Transaction<'_, Sqlite>, SqlxError>> {
    let begin = if options.is_read_only() || connection.is_in_transaction() {
        // A savepoint inside a transaction.
        Connection::begin(connection)
    } else {
        Connection::begin_with(connection, "BEGIN IMMEDIATE")
    };

    Box::pin(async move { Ok(begin.await?) })
}

impl MigrationConnection for SqliteConnection {
    // The future is boxed, with the `Send` bound stated, because the compiler
    // cannot prove it for SQLx's executor inside an `async fn`.
    fn run_script<'a>(
        &'a mut self,
        script: &'a str,
    ) -> impl Future<Output = Result<(), SqlxError>> + Send + 'a {
        let execution: BoxFuture<'a, _> =
            Box::pin(sqlx::Executor::execute(self, sqlx::raw_sql(script)));

        async move {
            execution.await?;

            Ok(())
        }
    }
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
