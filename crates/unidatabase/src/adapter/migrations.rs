//! Applying and recording migrations, shared by every adapter.
//!
//! The databases differ in how they lock:
//!
//! - PostgreSQL takes an advisory lock that belongs to the transaction.
//! - SQLite takes its write lock, which a transaction does when it begins.
//! - MySQL commits on schema changes, so the lock belongs to the session.

use std::{future::Future, time::Duration, time::Instant};

use crate::interface::{
    Context, DatabaseError, Dialect, Driver, ExecuteSearch, ExecuteSql, Migration, MigrationError,
    MigrationHistory, SqlTarget, Statement, Target, Transactionable,
};
use crate::params;

// -------------------- Connection --------------------

/// A connection that can run migrations.
pub(crate) trait MigrationConnection:
    Driver<Target: SqlTarget, Error: From<MigrationError>> + Transactionable<Transaction = Self>
{
    /// Runs a script of any number of statements.
    fn run_script<'a>(
        &'a mut self,
        script: &'a str,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send + 'a;
}

fn dialect<C: Context>() -> Dialect {
    <C::Target as Target>::DIALECT
}

// -------------------- Entry points --------------------

#[derive(Clone, Copy)]
enum Direction {
    Up,
    Down,
}

/// The identifiers recorded as applied.
pub(crate) async fn applied<C: MigrationConnection>(
    connection: &mut C,
    history: &MigrationHistory,
) -> Result<Vec<String>, C::Error> {
    let session = begin_session(connection, history).await?;
    let outcome = async {
        create_history(connection, history).await?;
        records(connection, history).await
    }
    .await;
    end_session(connection, history, session).await?;

    Ok(outcome?.into_iter().map(|(id, _)| id).collect())
}

/// Applies the migrations that are not yet applied, in order.
pub(crate) async fn apply<C: MigrationConnection>(
    connection: &mut C,
    history: &MigrationHistory,
    migrations: &[Migration],
) -> Result<(), C::Error> {
    let session = begin_session(connection, history).await?;
    let outcome = async {
        create_history(connection, history).await?;

        // Look for changes first, so that nothing is applied if there are any.
        let applied = records(connection, history).await?;
        let mut pending = Vec::new();
        for migration in migrations {
            if !is_recorded(&applied, migration)? {
                pending.push(migration);
            }
        }
        for migration in pending {
            run_locked(connection, history, migration, Direction::Up).await?;
        }
        Ok(())
    }
    .await;
    let ended = end_session(connection, history, session).await;

    outcome.and(ended)
}

/// Rolls a migration back, if it is applied and has a down script.
pub(crate) async fn rollback<C: MigrationConnection>(
    connection: &mut C,
    history: &MigrationHistory,
    migration: &Migration,
) -> Result<(), C::Error> {
    if migration.down.is_none() {
        return Ok(());
    }

    let session = begin_session(connection, history).await?;
    let outcome = async {
        create_history(connection, history).await?;
        run_locked(connection, history, migration, Direction::Down).await
    }
    .await;
    let ended = end_session(connection, history, session).await;

    outcome.and(ended)
}

// -------------------- Running --------------------

/// How long to wait for the lock.
const PATIENCE: Duration = Duration::from_secs(60);

/// Runs one migration in a transaction that holds the lock.
async fn run_locked<C: MigrationConnection>(
    connection: &mut C,
    history: &MigrationHistory,
    migration: &Migration,
    direction: Direction,
) -> Result<(), C::Error> {
    if dialect::<C>() != Dialect::Sqlite {
        return connection
            .transaction(async |transaction| {
                lock_transaction(transaction, history).await?;
                run_unrecorded(transaction, history, migration, direction).await
            })
            .await;
    }

    // Beginning the transaction waits for the lock, for as long as the busy
    // timeout allows.
    let deadline = Instant::now() + PATIENCE;
    loop {
        let mut started = false;
        let outcome: Result<(), C::Error> = connection
            .transaction(async |transaction| {
                started = true;
                run_unrecorded(transaction, history, migration, direction).await
            })
            .await;
        match outcome {
            Err(error) if !started && is_locked(&error) => {
                if Instant::now() >= deadline {
                    return Err(MigrationError::LockTimeout.into());
                }
            }
            outcome => return outcome,
        }
    }
}

fn is_locked(error: &impl DatabaseError) -> bool {
    error.to_string().contains("locked")
}

/// Runs one migration and updates its record, unless another caller did while
/// this one waited for the lock.
async fn run_unrecorded<C: MigrationConnection>(
    connection: &mut C,
    history: &MigrationHistory,
    migration: &Migration,
    direction: Direction,
) -> Result<(), C::Error> {
    let table = history.table();
    let placeholder = |position: usize| match dialect::<C>() {
        Dialect::Postgres => format!("${position}"),
        _ => "?".to_owned(),
    };
    let applied = records(connection, history).await?;

    let (script, record) = match direction {
        Direction::Up => {
            if is_recorded(&applied, migration)? {
                return Ok(());
            }
            let sql = format!(
                "INSERT INTO {table} (id, checksum) VALUES ({}, {})",
                placeholder(1),
                placeholder(2)
            );
            let parameters = params![migration.id.as_str(), migration.checksum()];
            (migration.up.as_str(), Statement::new(sql, parameters))
        }
        Direction::Down => {
            if !applied.iter().any(|(id, _)| *id == migration.id) {
                return Ok(());
            }
            let sql = format!("DELETE FROM {table} WHERE id = {}", placeholder(1));
            let script = migration.down.as_deref().unwrap_or_default();
            (script, Statement::new(sql, params![migration.id.as_str()]))
        }
    };

    if !script.trim().is_empty() {
        connection.run_script(script).await?;
    }
    connection.execute_sql(record).await?;

    Ok(())
}

// -------------------- History table --------------------

/// Creates the table, or adds the column that older versions did not have.
async fn create_history<C: MigrationConnection>(
    connection: &mut C,
    history: &MigrationHistory,
) -> Result<(), C::Error> {
    let create = format!(
        "CREATE TABLE IF NOT EXISTS {} (id VARCHAR(255) PRIMARY KEY, checksum VARCHAR(32))",
        history.table()
    );

    match dialect::<C>() {
        // Creating a table concurrently can fail despite `IF NOT EXISTS`.
        Dialect::Postgres => {
            connection
                .transaction(async |transaction| {
                    lock_transaction(transaction, history).await?;
                    transaction.execute_sql(create.as_str()).await?;
                    add_checksum(transaction, history).await
                })
                .await
        }
        // Only takes the write lock if there is something to change.
        Dialect::Sqlite => {
            connection.execute_sql(create).await?;
            if has_checksum(connection, history).await? {
                return Ok(());
            }
            connection
                .transaction(async |transaction| add_checksum(transaction, history).await)
                .await
        }
        _ => {
            connection.execute_sql(create).await?;
            add_checksum(connection, history).await
        }
    }
}

async fn add_checksum<C: MigrationConnection>(
    connection: &mut C,
    history: &MigrationHistory,
) -> Result<(), C::Error> {
    if !has_checksum(connection, history).await? {
        let table = history.table();
        connection
            .execute_sql(format!(
                "ALTER TABLE {table} ADD COLUMN checksum VARCHAR(32)"
            ))
            .await?;
    }

    Ok(())
}

async fn has_checksum<C: MigrationConnection>(
    connection: &mut C,
    history: &MigrationHistory,
) -> Result<bool, C::Error> {
    let table = history.table();
    let source = match dialect::<C>() {
        Dialect::Postgres => format!(
            "pg_attribute WHERE attrelid = to_regclass('{table}') \
             AND attname = 'checksum' AND NOT attisdropped"
        ),
        Dialect::Sqlite => format!("pragma_table_info('{table}') WHERE name = 'checksum'"),
        _ => format!(
            "information_schema.columns WHERE table_schema = DATABASE() \
             AND table_name = '{table}' AND column_name = 'checksum'"
        ),
    };
    let (count,): (i64,) = connection
        .execute_search_one(format!("SELECT COUNT(*) AS total FROM {source}"))
        .await?;

    Ok(count > 0)
}

/// An identifier and the checksum, if one was recorded.
type Record = (String, Option<String>);

async fn records<C: MigrationConnection>(
    connection: &mut C,
    history: &MigrationHistory,
) -> Result<Vec<Record>, C::Error> {
    connection
        .execute_search(format!(
            "SELECT id, checksum FROM {} ORDER BY id",
            history.table()
        ))
        .await
}

/// Whether `migration` is recorded. Fails if its script is not the one that was
/// applied, as far as that is known.
fn is_recorded(applied: &[Record], migration: &Migration) -> Result<bool, MigrationError> {
    let Some((_, recorded)) = applied.iter().find(|(id, _)| *id == migration.id) else {
        return Ok(false);
    };
    match (recorded, migration.checksum()) {
        (Some(recorded), Some(current)) if *recorded != current => {
            Err(MigrationError::Changed(migration.id.clone()))
        }
        _ => Ok(true),
    }
}

// -------------------- Locks --------------------

/// PostgreSQL: held until the transaction ends, so a cancelled call cannot leak
/// it.
async fn lock_transaction<C: MigrationConnection>(
    connection: &mut C,
    history: &MigrationHistory,
) -> Result<(), C::Error> {
    if dialect::<C>() == Dialect::Postgres {
        connection
            .execute_sql(format!(
                "SELECT pg_advisory_xact_lock(hashtext('{}'))",
                history.table()
            ))
            .await?;
    }

    Ok(())
}

/// What [`end_session`] has to undo.
enum Session {
    Unchanged,
    /// SQLite: the busy timeout that was configured, in milliseconds.
    BusyTimeout(i64),
    /// MySQL: the session holds the lock.
    Locked,
}

/// Prepares the connection to wait for other migrators.
async fn begin_session<C: MigrationConnection>(
    connection: &mut C,
    history: &MigrationHistory,
) -> Result<Session, C::Error> {
    match dialect::<C>() {
        // Diesel's default is not to wait for locks at all.
        Dialect::Sqlite => {
            let (configured,): (i64,) =
                connection.execute_search_one("PRAGMA busy_timeout").await?;
            set_busy_timeout(connection, configured.max(5000)).await?;

            Ok(Session::BusyTimeout(configured))
        }
        // The adapters close the connection if the call is cancelled before
        // `end_session`.
        Dialect::MySql => {
            let (acquired,): (Option<i64>,) = connection
                .execute_search_one(format!(
                    "SELECT GET_LOCK({}, {}) AS acquired",
                    session_lock(history),
                    PATIENCE.as_secs()
                ))
                .await?;
            if acquired == Some(1) {
                Ok(Session::Locked)
            } else {
                Err(MigrationError::LockTimeout.into())
            }
        }
        _ => Ok(Session::Unchanged),
    }
}

async fn end_session<C: MigrationConnection>(
    connection: &mut C,
    history: &MigrationHistory,
    session: Session,
) -> Result<(), C::Error> {
    match session {
        Session::Unchanged => Ok(()),
        Session::BusyTimeout(configured) => set_busy_timeout(connection, configured).await,
        Session::Locked => {
            let _: (Option<i64>,) = connection
                .execute_search_one(format!(
                    "SELECT RELEASE_LOCK({}) AS released",
                    session_lock(history)
                ))
                .await?;
            Ok(())
        }
    }
}

/// Named after the database too, since MySQL's named locks are server-wide.
fn session_lock(history: &MigrationHistory) -> String {
    format!(
        "CONCAT('unidatabase:', MD5(CONCAT(DATABASE(), ':{}')))",
        history.table()
    )
}

async fn set_busy_timeout<C: MigrationConnection>(
    connection: &mut C,
    milliseconds: i64,
) -> Result<(), C::Error> {
    // The pragma returns a row, which not every driver lets `run` ignore.
    let _: Vec<(i64,)> = connection
        .execute_search(format!("PRAGMA busy_timeout = {milliseconds}"))
        .await?;

    Ok(())
}
