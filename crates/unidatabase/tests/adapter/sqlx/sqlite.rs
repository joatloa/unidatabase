#![cfg(feature = "sqlx-sqlite")]

use std::time::Duration;

use ::sqlx::{
    Connection, SqliteConnection, SqlitePool,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};
use unidatabase::*;

use crate::common::{self, sqlite as suite};

// -------------------- Setup --------------------

/// Options for a database file of the test's own.
fn options(test: &str) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(common::sqlite_file(&format!("sqlx_{test}")))
        .create_if_missing(true)
}

/// One connection, so that session state is visible to the next statement.
async fn pool(test: &str) -> SqlitePool {
    SqlitePoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(2))
        .connect_with(options(test))
        .await
        .unwrap()
}

#[test]
fn identity() {
    common::assert_identity::<SqlitePool>(Adapter::Sqlx, Dialect::Sqlite);
}

// -------------------- Capabilities --------------------

#[tokio::test]
async fn search() {
    suite::search(&mut pool("search").await).await;
}

#[tokio::test]
async fn insert() {
    suite::insert(&mut pool("insert").await).await;
}

#[tokio::test]
async fn update() {
    suite::update(&mut pool("update").await).await;
}

#[tokio::test]
async fn delete() {
    suite::delete(&mut pool("delete").await).await;
}

#[tokio::test]
async fn sql() {
    suite::sql(&mut pool("sql").await).await;
}

#[tokio::test]
async fn create_table() {
    suite::create_table(&mut pool("create_table").await).await;
}

#[tokio::test]
async fn drop_table() {
    suite::drop_table(&mut pool("drop_table").await).await;
}

#[tokio::test]
async fn alter_table() {
    suite::alter_table(&mut pool("alter_table").await).await;
}

#[tokio::test]
async fn create_index() {
    suite::create_index(&mut pool("create_index").await).await;
}

#[tokio::test]
async fn drop_index() {
    suite::drop_index(&mut pool("drop_index").await).await;
}

#[tokio::test]
async fn create_view() {
    suite::create_view(&mut pool("create_view").await).await;
}

#[tokio::test]
async fn drop_view() {
    suite::drop_view(&mut pool("drop_view").await).await;
}

#[tokio::test]
async fn values() {
    suite::values(&mut pool("values").await).await;
}

// -------------------- Transactions --------------------

#[tokio::test]
async fn transactions_on_every_executor() {
    let mut pool = pool("transactions").await;
    suite::transactions(&mut pool, "pool").await;

    {
        let mut pooled = Poolable::acquire(&pool).await.unwrap();
        suite::transactions(&mut pooled, "pooled").await;

        // Inside a SQLx transaction, ours become savepoints.
        let mut transaction = pooled.begin().await.unwrap();
        suite::transactions(&mut transaction, "sqlx_transaction").await;
        transaction.rollback().await.unwrap();
    }

    let mut plain = SqliteConnection::connect_with(&options("plain_connection"))
        .await
        .unwrap();
    suite::transactions(&mut plain, "connection").await;
}

// -------------------- Pooling --------------------

#[tokio::test]
async fn pooling() {
    common::pooling(&pool("pooling").await).await;
}

// -------------------- Migrations --------------------

#[tokio::test]
async fn migrations() {
    let mut db = pool("migrations").await;

    common::migration_lifecycle(&mut db, "sqlx_sqlite").await;
    suite::failed_migration(&mut db, "sqlx_sqlite").await;
}

// -------------------- SQLx specifics --------------------

/// SQLx reports declared types, so booleans and temporals keep their variant.
#[tokio::test]
async fn declared_types() {
    let mut db = pool("declared_types").await;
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
            Value::Bool(true),
            Value::Date("2026-01-02".into()),
            Value::Null(Some(ValueType::Timestamp)),
        ]
    );
}
