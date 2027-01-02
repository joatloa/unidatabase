//! Concurrent `Migrator::run` calls apply every migration exactly once.
//!
//! Each caller has a pool of its own, as separate processes would.
#![allow(dead_code, unused_imports)]

#[path = "common/env.rs"]
mod env;

use unidatabase::*;

// -------------------- Constants --------------------

const CALLERS: usize = 8;

// -------------------- Helpers --------------------

/// `pause` is SQL that keeps a migration running long enough to be raced.
async fn race<D>(databases: Vec<D>, prefix: &'static str, pause: &'static str)
where
    D: ExecuteMigration + ExecuteSql + Send + 'static,
    D::Error: std::fmt::Debug + Send,
    <D::Target as Target>::Compiled: From<String>,
{
    let mut databases = databases;
    let tables = [format!("{prefix}_first"), format!("{prefix}_second")];
    let adopted = format!("{prefix}_adopted");

    // ----- Reset Previous State
    // Left over from an earlier run.
    let first = &mut databases[0];
    first
        .applied_migrations(&MigrationHistory::default())
        .await
        .unwrap();
    for table in &tables {
        first
            .execute_sql(format!("DROP TABLE IF EXISTS {table}"))
            .await
            .unwrap();
    }
    for id in tables.iter().chain([&adopted]) {
        first
            .execute_sql(format!(
                "DELETE FROM __unidatabase_migrations WHERE id = '{id}'"
            ))
            .await
            .unwrap();
    }

    // ----- Build Migrations
    // Fails if run twice: the table already exists.
    let migrations: Vec<Migration> = tables
        .iter()
        .map(|table| {
            Migration::new(
                table.clone(),
                format!("CREATE TABLE {table} (n INTEGER); {pause} INSERT INTO {table} VALUES (1)"),
            )
        })
        .collect();

    // ----- Run Concurrent Callers
    let callers: Vec<_> = databases
        .into_iter()
        .map(|mut database| {
            let migrator = Migrator::new(migrations.clone()).unwrap();
            tokio::spawn(async move {
                let outcome = migrator.run(&mut database).await;
                (database, outcome)
            })
        })
        .collect();

    // ----- Collect Outcomes
    let mut databases = Vec::new();
    for caller in callers {
        let (database, outcome) = caller.await.unwrap();
        outcome.expect("every caller succeeds");
        databases.push(database);
    }

    // ----- Verify Single Application
    let db = &mut databases[0];
    for table in &tables {
        // One row: the script ran once.
        let deleted = db
            .execute_sql(format!("DELETE FROM {table}"))
            .await
            .unwrap();
        assert_eq!(deleted, 1, "{table}");
    }

    // ----- Verify Marked Migrations
    // A marked migration is recorded and never run.
    db.mark_applied(&MigrationHistory::default(), &adopted)
        .await
        .unwrap();
    db.mark_applied(&MigrationHistory::default(), &adopted)
        .await
        .unwrap();
    let skipped = Migrator::new(vec![Migration::new(adopted.clone(), "this is not SQL")]).unwrap();
    skipped
        .run(db)
        .await
        .expect("marked migrations are skipped");
    let applied = db
        .applied_migrations(&MigrationHistory::default())
        .await
        .unwrap();
    assert_eq!(applied.iter().filter(|id| **id == adopted).count(), 1);
}

// -------------------- SQLx Tests --------------------

macro_rules! sqlx_server {
    ($module:ident, $feature:literal, $variable:literal, $pool:ident, $pause:literal) => {
        #[cfg(feature = $feature)]
        #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
        async fn $module() {
            let Some(url) = env::server_url($variable) else {
                return;
            };
            let mut pools = Vec::new();
            for _ in 0..CALLERS {
                pools.push(::sqlx::$pool::connect(&url).await.unwrap());
            }
            race(pools, stringify!($module), $pause).await;
        }
    };
}

sqlx_server!(
    sqlx_postgres,
    "sqlx-postgres",
    "SQLX_POSTGRES_URL",
    PgPool,
    "SELECT pg_sleep(0.2);"
);
sqlx_server!(
    sqlx_mysql,
    "sqlx-mysql",
    "SQLX_MYSQL_URL",
    MySqlPool,
    "DO SLEEP(0.2);"
);

#[cfg(feature = "sqlx-sqlite")]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sqlx_sqlite() {
    use ::sqlx::{SqlitePool, sqlite::SqliteConnectOptions};

    let options = SqliteConnectOptions::new()
        .filename(env::sqlite_file("locks_sqlx"))
        .create_if_missing(true);
    let mut pools = Vec::new();
    for _ in 0..CALLERS {
        pools.push(SqlitePool::connect_with(options.clone()).await.unwrap());
    }
    race(pools, "sqlx_sqlite", "").await;
}

// -------------------- Diesel Tests --------------------

macro_rules! diesel_test {
    ($module:ident, $feature:literal, $path:ident, $pool:ident, $url:expr, $pause:literal) => {
        #[cfg(feature = $feature)]
        #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
        async fn $module() {
            use diesel_async::pooled_connection::AsyncDieselConnectionManager;
            use unidatabase::adapter::diesel::$path::$pool;

            let Some(url) = $url else {
                return;
            };
            let pools: Vec<_> = (0..CALLERS)
                .map(|_| {
                    $pool::builder(AsyncDieselConnectionManager::new(url.clone()))
                        .max_size(1)
                        .build()
                        .unwrap()
                })
                .collect();
            race(pools, stringify!($module), $pause).await;
        }
    };
}

diesel_test!(
    diesel_postgres,
    "diesel-postgres",
    postgres,
    PgPool,
    env::server_url("DIESEL_POSTGRES_URL"),
    "SELECT pg_sleep(0.2);"
);
diesel_test!(
    diesel_mysql,
    "diesel-mysql",
    mysql,
    MySqlPool,
    env::server_url("DIESEL_MYSQL_URL"),
    "DO SLEEP(0.2);"
);
diesel_test!(
    diesel_sqlite,
    "diesel-sqlite",
    sqlite,
    SqlitePool,
    Some(env::sqlite_file("locks_diesel")),
    ""
);
