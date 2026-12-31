//! SQLite through Diesel Async.
//!
//! The connection is Diesel's synchronous one, run on Tokio's blocking threads.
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
//! Diesel does not report declared column types, so values come back by storage
//! class only: `Int`, `Float`, `Text`, `Bytes` or an untyped `NULL`. Booleans
//! are `Int`, and temporal values are `Text`.

use async_stream::try_stream;
use diesel::{
    QueryableByName,
    connection::AnsiTransactionManager,
    deserialize,
    query_builder::{BoxedSqlQuery, SqlQuery},
    row::{Field, NamedRow, Row},
    sql_types::{BigInt, Binary, Bool, Double, Nullable, Text},
    sqlite::{Sqlite, SqliteType, SqliteValue},
};
use diesel_async::{
    AsyncConnection, RunQueryDsl, SimpleAsyncConnection, TransactionManager,
    pooled_connection::deadpool::Pool, sync_connection_wrapper::SyncConnectionWrapper,
};
use futures_core::Stream;

use super::{DieselError, lease::Lease, macros::executors, row::RawRow};
use crate::adapter::{
    migrations::{self, MigrationConnection},
    session::{Discard, Session},
};
use crate::interface::{DynamicRow, Statement, TransactionOptions, Value};

/// An asynchronous SQLite connection.
pub type SqliteConnection = SyncConnectionWrapper<diesel::SqliteConnection>;
/// A `deadpool` pool of [`SqliteConnection`]s.
pub type SqlitePool = Pool<SqliteConnection>;

// -------------------- Executors --------------------
//
// Generates the trait implementations. They call the functions in the next
// section.

executors! {
    connection: SqliteConnection,
    target: crate::interface::Sqlite,
}

// -------------------- Execution: called by `executors!` --------------------
//
// `executors!` calls these functions by name to implement the traits.

async fn fetch(
    connection: &mut SqliteConnection,
    statement: Statement,
) -> Result<Vec<DynamicRow>, DieselError> {
    let rows: Vec<RawRow> = bind(statement)?.load(connection).await?;

    rows.into_iter().map(RawRow::finish).collect()
}

/// Like [`fetch`]. Diesel runs the whole query on a blocking thread, so all rows
/// are still loaded first, but only decoded one by one.
fn rows(
    connection: &mut SqliteConnection,
    statement: Statement,
) -> impl Stream<Item = Result<DynamicRow, DieselError>> + Send {
    try_stream! {
        for await row in bind(statement)?.load_stream::<RawRow>(connection).await? {
            yield row?.finish()?;
        }
    }
}

async fn run(connection: &mut SqliteConnection, statement: Statement) -> Result<u64, DieselError> {
    let rows_affected = bind(statement)?.execute(connection).await?;

    Ok(rows_affected as u64)
}

/// Takes the write lock at once, unless the transaction only reads. A plain
/// `BEGIN` starts as a reader, and SQLite refuses to turn a reader into a writer
/// once another connection has written, whatever the busy timeout.
async fn begin(
    connection: &mut SqliteConnection,
    options: TransactionOptions,
) -> Result<(), DieselError> {
    type Manager = <SqliteConnection as AsyncConnection>::TransactionManager;

    if !options.is_read_only() {
        let outcome = connection
            .spawn_blocking(|connection| {
                AnsiTransactionManager::begin_transaction_sql(connection, "BEGIN IMMEDIATE")
            })
            .await;
        match outcome {
            // Only a savepoint is possible.
            Err(diesel::result::Error::AlreadyInTransaction) => {}
            outcome => return Ok(outcome?),
        }
    }

    Ok(Manager::begin_transaction(connection).await?)
}

impl MigrationConnection for SqliteConnection {
    async fn run_script<'a>(&'a mut self, script: &'a str) -> Result<(), DieselError> {
        self.batch_execute(script).await?;

        Ok(())
    }
}

// -------------------- Parameter binding --------------------

type SqliteQuery = BoxedSqlQuery<'static, Sqlite, SqlQuery>;

fn bind(statement: Statement) -> Result<SqliteQuery, DieselError> {
    let mut query = diesel::sql_query(statement.sql).into_boxed::<Sqlite>();

    for value in statement.parameters {
        query = match value {
            Value::Null(_) => query.bind::<Nullable<Text>, _>(None::<String>),
            Value::Bool(v) => query.bind::<Bool, _>(v),
            Value::Int(v) => query.bind::<BigInt, _>(v),
            Value::UInt(v) => query.bind::<BigInt, _>(signed(v)?),
            Value::BigInt(v) => query.bind::<BigInt, _>(signed(v)?),
            Value::Float(v) => query.bind::<Double, _>(v),
            Value::Bytes(v) => query.bind::<Binary, _>(v),
            Value::Text(v)
            | Value::Decimal(v)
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

fn signed(value: impl TryInto<i64>) -> Result<i64, DieselError> {
    value.try_into().map_err(|_| {
        DieselError::Unsupported("SQLite integers are limited to the signed 64-bit range".into())
    })
}

// -------------------- Row decoding --------------------

impl QueryableByName<Sqlite> for RawRow {
    fn build<'a>(row: &impl NamedRow<'a, Sqlite>) -> deserialize::Result<Self> {
        let mut decoded = RawRow::with_capacity(Row::field_count(row));

        for index in 0..Row::field_count(row) {
            let field = Row::get(row, index).ok_or("missing column")?;

            let value = field.value();
            let type_name = value.as_ref().and_then(type_name);

            decoded.push(field.field_name(), type_name, Ok(decode_value(value)));
        }

        Ok(decoded)
    }
}

fn decode_value(value: Option<SqliteValue<'_, '_, '_>>) -> Value {
    let Some(mut value) = value else {
        return Value::Null(None);
    };

    match value.value_type() {
        Some(SqliteType::Binary) => Value::Bytes(value.read_blob().to_vec()),
        Some(SqliteType::Text) => Value::Text(value.read_text().to_owned()),
        Some(SqliteType::Float | SqliteType::Double) => Value::Float(value.read_double()),
        Some(_) => Value::Int(value.read_long()),
        None => Value::Null(None),
    }
}

/// The storage class of a value.
fn type_name(value: &SqliteValue<'_, '_, '_>) -> Option<&'static str> {
    Some(match value.value_type()? {
        SqliteType::Binary => "BLOB",
        SqliteType::Text => "TEXT",
        SqliteType::Float | SqliteType::Double => "REAL",
        _ => "INTEGER",
    })
}
