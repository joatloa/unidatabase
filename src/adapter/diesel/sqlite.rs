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

use std::time::{Duration, Instant};

use diesel::{
    QueryableByName, deserialize,
    query_builder::{BoxedSqlQuery, SqlQuery},
    row::{Field, NamedRow, Row},
    sql_types::{BigInt, Binary, Bool, Double, Nullable, Text},
    sqlite::{Sqlite, SqliteType, SqliteValue},
};
use diesel_async::{
    RunQueryDsl, SimpleAsyncConnection, pooled_connection::deadpool::Pool,
    sync_connection_wrapper::SyncConnectionWrapper,
};

use super::{
    DieselError,
    lease::Lease,
    macros::{CREATE_MIGRATION_TABLE, SELECT_MIGRATIONS, executors},
    row::RawRow,
};
use crate::interface::{DynamicRow, Migration, Statement, Value};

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
    placeholder: "?",
}

// -------------------- Execution: called by `executors!` --------------------
//
// `executors!` calls these three functions by name to implement the traits.

async fn fetch(
    connection: &mut SqliteConnection,
    statement: Statement,
) -> Result<Vec<DynamicRow>, DieselError> {
    let rows: Vec<RawRow> = bind(statement)?.load(connection).await?;

    rows.into_iter().map(RawRow::finish).collect()
}

async fn run(connection: &mut SqliteConnection, statement: Statement) -> Result<u64, DieselError> {
    let rows_affected = bind(statement)?.execute(connection).await?;

    Ok(rows_affected as u64)
}

/// Runs a script of any number of statements.
async fn run_script(connection: &mut SqliteConnection, script: &str) -> Result<(), DieselError> {
    connection.batch_execute(script).await?;

    Ok(())
}

// -------------------- Migrations --------------------

async fn create_migration_table(connection: &mut SqliteConnection) -> Result<(), DieselError> {
    run(connection, CREATE_MIGRATION_TABLE.into()).await?;

    Ok(())
}

async fn migrate(
    connection: &mut SqliteConnection,
    migrations: &[Migration],
) -> Result<(), DieselError> {
    for migration in migrations {
        let migration = migration.clone();
        // Runs on a blocking thread, to completion, even if the caller is
        // cancelled.
        connection
            .spawn_blocking(move |connection| apply_locked(connection, &migration))
            .await?;
    }

    Ok(())
}

/// Applies a migration while holding SQLite's write lock, taken at once so
/// that other migrators wait for it, for up to a minute.
///
/// Waits at least 5 seconds for other connections' locks, so that a commit is
/// not refused while another migrator is reading. The connection's own busy
/// timeout is restored afterwards.
fn apply_locked(
    connection: &mut diesel::SqliteConnection,
    migration: &Migration,
) -> diesel::QueryResult<()> {
    use diesel::{RunQueryDsl, connection::SimpleConnection};

    let configured: BusyTimeout =
        RunQueryDsl::get_result(diesel::sql_query("PRAGMA busy_timeout"), connection)?;
    connection.batch_execute(&format!(
        "PRAGMA busy_timeout = {}",
        configured.timeout.max(5000)
    ))?;

    let outcome = apply_in_transaction(connection, migration);
    connection.batch_execute(&format!("PRAGMA busy_timeout = {}", configured.timeout))?;

    outcome
}

fn apply_in_transaction(
    connection: &mut diesel::SqliteConnection,
    migration: &Migration,
) -> diesel::QueryResult<()> {
    use diesel::{Connection, result::Error};

    let deadline = Instant::now() + Duration::from_secs(60);

    loop {
        let mut started = false;
        let outcome = connection.immediate_transaction(|connection| {
            started = true;
            apply_unrecorded(connection, migration)
        });

        match outcome {
            // Already inside a transaction: only a savepoint is possible.
            Err(Error::AlreadyInTransaction) => {
                return connection
                    .transaction(|connection| apply_unrecorded(connection, migration));
            }
            Err(Error::DatabaseError(_, information))
                if !started
                    && information.message().contains("locked")
                    && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(50));
            }
            outcome => return outcome,
        }
    }
}

#[derive(QueryableByName)]
struct BusyTimeout {
    #[diesel(sql_type = diesel::sql_types::Integer)]
    timeout: i32,
}

#[derive(QueryableByName)]
struct Recorded {
    #[diesel(sql_type = BigInt)]
    total: i64,
}

fn apply_unrecorded(
    connection: &mut diesel::SqliteConnection,
    migration: &Migration,
) -> diesel::QueryResult<()> {
    use diesel::{RunQueryDsl, connection::SimpleConnection};

    connection.batch_execute(CREATE_MIGRATION_TABLE)?;
    let recorded: Recorded = RunQueryDsl::get_result(
        diesel::sql_query("SELECT COUNT(*) AS total FROM __unidatabase_migrations WHERE id = ?")
            .bind::<Text, _>(migration.id.as_str()),
        connection,
    )?;
    if recorded.total > 0 {
        return Ok(());
    }
    if !migration.up.trim().is_empty() {
        connection.batch_execute(&migration.up)?;
    }
    RunQueryDsl::execute(
        diesel::sql_query("INSERT INTO __unidatabase_migrations (id) VALUES (?)")
            .bind::<Text, _>(migration.id.as_str()),
        connection,
    )?;

    Ok(())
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
