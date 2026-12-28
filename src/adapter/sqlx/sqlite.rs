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

use sqlx::Transaction;
use sqlx::{
    Column, Connection, Row, Sqlite, SqliteConnection, TypeInfo, ValueRef,
    query::Query,
    sqlite::{SqliteArguments, SqliteRow},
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
// `executors!` calls these three functions by name to implement the traits.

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

// -------------------- Migrations --------------------

fn create_migration_table(
    connection: &mut SqliteConnection,
) -> BoxFuture<'_, Result<(), SqlxError>> {
    Box::pin(async move {
        run(connection, CREATE_MIGRATION_TABLE.into()).await?;

        Ok(())
    })
}

fn migrate<'a>(
    connection: &'a mut SqliteConnection,
    migrations: &'a [Migration],
) -> BoxFuture<'a, Result<(), SqlxError>> {
    Box::pin(async move {
        create_migration_table(connection).await?;
        let applied = fetch(connection, SELECT_MIGRATIONS.into()).await?;

        for migration in migrations {
            if is_recorded(&applied, &migration.id) {
                continue;
            }
            apply_locked(connection, migration).await?;
        }

        Ok(())
    })
}

/// Applies a migration while holding SQLite's write lock, taken at once so
/// that other migrators wait for it. Each attempt waits for the connection's
/// busy timeout, 5 seconds by default.
async fn apply_locked(
    connection: &mut SqliteConnection,
    migration: &Migration,
) -> Result<(), SqlxError> {
    let mut attempts = 0;

    loop {
        let error = match Connection::begin_with(&mut *connection, "BEGIN IMMEDIATE").await {
            Ok(transaction) => return finish(transaction, migration).await,
            Err(error) => error,
        };

        match error {
            // Already inside a transaction: only a savepoint is possible.
            sqlx::Error::InvalidSavePointStatement => {
                let transaction = Connection::begin(connection).await?;
                return finish(transaction, migration).await;
            }
            // `SQLITE_BUSY`
            sqlx::Error::Database(error)
                if error.code().as_deref() == Some("5") && attempts < 12 =>
            {
                attempts += 1;
            }
            error => return Err(error.into()),
        }
    }
}

/// Applies the migration, unless another caller did while this one waited.
async fn finish(
    mut transaction: Transaction<'_, Sqlite>,
    migration: &Migration,
) -> Result<(), SqlxError> {
    match apply_unrecorded(&mut transaction, migration).await {
        Ok(()) => Ok(transaction.commit().await?),
        Err(error) => {
            let _ = transaction.rollback().await;
            Err(error)
        }
    }
}

/// Runs one migration and records it, unless it is already recorded.
async fn apply_unrecorded(
    connection: &mut SqliteConnection,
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
