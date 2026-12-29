//! Concurrent transactions that read and then write must wait for each other
//! instead of failing with `database is locked`.
#![cfg(any(feature = "sqlx-sqlite", feature = "diesel-sqlite"))]
#![allow(dead_code)]

#[path = "common/env.rs"]
mod env;

use unidatabase::*;

// -------------------- Constants --------------------

const TASKS: i64 = 8;
const ROUNDS: i64 = 25;

// -------------------- Helpers --------------------

/// Every task increments one counter, reading it before writing it. A lost
/// update or a refused lock fails the test.
async fn contend<D>(mut databases: Vec<D>)
where
    D: Transactionable<Target = Sqlite> + ExecuteSql + ExecuteSearch + Send + 'static,
    D::Transaction: ExecuteSearch + ExecuteUpdate,
    D::Error: std::fmt::Debug + Send,
{
    let first = &mut databases[0];
    first
        .execute_sql("CREATE TABLE counter (n INTEGER NOT NULL)")
        .await
        .unwrap();
    first
        .execute_sql("INSERT INTO counter VALUES (0)")
        .await
        .unwrap();

    let tasks: Vec<_> = databases
        .into_iter()
        .map(|mut db| {
            tokio::spawn(async move {
                for _ in 0..ROUNDS {
                    let outcome: Result<(), D::Error> = db
                        .transaction(async move |tx| {
                            let rows: Vec<(i64,)> =
                                tx.execute_search("SELECT n FROM counter").await?;
                            let next = rows[0].0 + 1;
                            tx.execute_update(("UPDATE counter SET n = ?", params![next]))
                                .await?;
                            Ok(())
                        })
                        .await;
                    outcome.expect("the transaction waits for the lock");
                }
                db
            })
        })
        .collect();

    let mut db = None;
    for task in tasks {
        db = Some(task.await.unwrap());
    }
    let rows: Vec<(i64,)> = db
        .unwrap()
        .execute_search("SELECT n FROM counter")
        .await
        .unwrap();
    assert_eq!(rows, [(TASKS * ROUNDS,)]);
}

// -------------------- Tests --------------------

#[cfg(feature = "sqlx-sqlite")]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sqlx() {
    use ::sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
    use std::time::Duration;

    let options = SqliteConnectOptions::new()
        .filename(env::sqlite_file("contention_sqlx"))
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(Duration::from_secs(20));
    let pool = SqlitePoolOptions::new()
        .max_connections(TASKS as u32)
        .connect_with(options)
        .await
        .unwrap();
    contend((0..TASKS).map(|_| pool.clone()).collect()).await;
}

#[cfg(feature = "diesel-sqlite")]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn diesel() {
    use diesel_async::pooled_connection::AsyncDieselConnectionManager;
    use unidatabase::adapter::diesel::sqlite::SqlitePool;

    let path = env::sqlite_file("contention_diesel");
    let mut databases = Vec::new();
    for _ in 0..TASKS {
        let mut pool = SqlitePool::builder(AsyncDieselConnectionManager::new(path.clone()))
            .max_size(1)
            .build()
            .unwrap();
        // Kept by the pool's only connection.
        pool.execute_sql("PRAGMA busy_timeout = 20000")
            .await
            .unwrap();
        pool.execute_sql("PRAGMA journal_mode = WAL").await.unwrap();
        databases.push(pool);
    }
    contend(databases).await;
}
