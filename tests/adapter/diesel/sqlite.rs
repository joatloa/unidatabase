#![cfg(feature = "diesel-sqlite")]

use std::time::Duration;

use deadpool::Runtime;

// `AsyncConnection` is not imported: its `transaction` would be ambiguous with
// `Transactionable::transaction`.
use diesel_async::pooled_connection::AsyncDieselConnectionManager;
use unidatabase::adapter::diesel::sqlite::{SqliteConnection, SqlitePool};
use unidatabase::*;

use crate::common::{self, sqlite as suite};

// -------------------- Setup --------------------

/// A connection manager for a database file of the test's own.
fn manager(test: &str) -> AsyncDieselConnectionManager<SqliteConnection> {
    AsyncDieselConnectionManager::new(common::sqlite_file(&format!("diesel_{test}")))
}

/// One connection, so that session state is visible to the next statement.
fn pool(test: &str) -> SqlitePool {
    SqlitePool::builder(manager(test))
        .max_size(1)
        .build()
        .unwrap()
}

#[test]
fn identity() {
    common::assert_identity::<SqlitePool>(Adapter::Diesel, Dialect::Sqlite);
}

// -------------------- Capabilities --------------------

#[tokio::test]
async fn search() {
    suite::search(&mut pool("search")).await;
}

#[tokio::test]
async fn insert() {
    suite::insert(&mut pool("insert")).await;
}

#[tokio::test]
async fn update() {
    suite::update(&mut pool("update")).await;
}

#[tokio::test]
async fn delete() {
    suite::delete(&mut pool("delete")).await;
}

#[tokio::test]
async fn sql() {
    suite::sql(&mut pool("sql")).await;
}

#[tokio::test]
async fn create_table() {
    suite::create_table(&mut pool("create_table")).await;
}

#[tokio::test]
async fn drop_table() {
    suite::drop_table(&mut pool("drop_table")).await;
}

#[tokio::test]
async fn alter_table() {
    suite::alter_table(&mut pool("alter_table")).await;
}

#[tokio::test]
async fn create_index() {
    suite::create_index(&mut pool("create_index")).await;
}

#[tokio::test]
async fn drop_index() {
    suite::drop_index(&mut pool("drop_index")).await;
}

#[tokio::test]
async fn create_view() {
    suite::create_view(&mut pool("create_view")).await;
}

#[tokio::test]
async fn drop_view() {
    suite::drop_view(&mut pool("drop_view")).await;
}

#[tokio::test]
async fn values() {
    suite::values(&mut pool("values")).await;
}

// -------------------- Transactions --------------------

#[tokio::test]
async fn transactions_on_every_executor() {
    let mut pool = pool("transactions");
    suite::transactions(&mut pool, "pool").await;

    {
        let mut pooled = Poolable::acquire(&pool).await.unwrap();
        suite::transactions(&mut pooled, "pooled").await;
    }

    let path = common::sqlite_file("diesel_plain_connection");
    let mut plain = <SqliteConnection as diesel_async::AsyncConnection>::establish(&path)
        .await
        .unwrap();
    suite::transactions(&mut plain, "connection").await;
}

// -------------------- Pooling --------------------

#[tokio::test]
async fn pooling() {
    // Give up at once when the only connection is taken.
    let pool = SqlitePool::builder(manager("pooling"))
        .max_size(1)
        .wait_timeout(Some(Duration::ZERO))
        .runtime(Runtime::Tokio1)
        .build()
        .unwrap();

    common::pooling(&pool).await;
}

// -------------------- Migrations --------------------

#[tokio::test]
async fn migrations() {
    let mut db = pool("migrations");

    common::migration_lifecycle(&mut db, "diesel_sqlite").await;
    suite::failed_migration(&mut db, "diesel_sqlite").await;
}

// -------------------- Diesel specifics --------------------

/// Diesel reports storage classes only.
#[tokio::test]
async fn storage_classes() {
    let mut db = pool("storage_classes");
    db.execute_sql("CREATE TABLE t (ok BOOLEAN, born DATE, at DATETIME)")
        .await
        .unwrap();
    db.execute_sql("INSERT INTO t VALUES (1, '2026-01-02', NULL)")
        .await
        .unwrap();

    let row = db
        .execute_search::<DynamicRow>("SELECT * FROM t")
        .await
        .unwrap()
        .remove(0);

    assert_eq!(
        row.values(),
        [
            Value::Int(1),
            Value::Text("2026-01-02".into()),
            Value::Null(None),
        ]
    );
}
