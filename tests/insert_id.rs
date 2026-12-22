//! `InsertResult::last_insert_id` across every bundled SQL adapter.

#![allow(unused)]

use unidatabase::capabilities::{Insertable, RawExecutable};
use uniquery::{
    builder::{InsertQueryBuilder, OnConflictBuilder},
    node::{InsertQueryNode, reference::col, value::val},
};

// -------------------- Shared Test Logic --------------------

fn insert(table: &str, name: &str) -> InsertQueryNode {
    InsertQueryBuilder::into(table)
        .columns(["name"])
        .values_row([val(name)])
        .into_inner()
}

fn upsert_update(table: &str, name: &str) -> InsertQueryNode {
    InsertQueryBuilder::into(table)
        .columns(["name"])
        .values_row([val(name)])
        .on_conflict(
            OnConflictBuilder::new()
                .columns(["name"])
                .do_update([(col("n"), val(1_i64))])
                .into_inner(),
        )
        .into_inner()
}

fn upsert_nothing(table: &str, name: &str) -> InsertQueryNode {
    InsertQueryBuilder::into(table)
        .columns(["name"])
        .values_row([val(name)])
        .on_conflict(
            OnConflictBuilder::new()
                .columns(["name"])
                .do_nothing()
                .into_inner(),
        )
        .into_inner()
}

#[cfg(any(feature = "sqlx-sqlite", feature = "diesel-sqlite"))]
async fn sqlite_insert_ids<D: Insertable + RawExecutable>(mut db: D) {
    for sql in [
        "CREATE TABLE u (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, n INTEGER)",
        "CREATE TABLE other (id INTEGER PRIMARY KEY)",
        "CREATE TABLE w (name TEXT PRIMARY KEY) WITHOUT ROWID",
    ] {
        db.execute_raw(sql).await.unwrap();
    }

    let first = db.insert(insert("u", "ada")).await.unwrap();
    assert_eq!(first.last_insert_id, Some(1));

    // Leave a different id behind on the connection.
    db.execute_raw("INSERT INTO other (id) VALUES (99)")
        .await
        .unwrap();

    let updated = db.insert(upsert_update("u", "ada")).await.unwrap();
    assert_eq!(updated.rows_affected, 1);
    assert_eq!(updated.last_insert_id, None);

    let skipped = db.insert(upsert_nothing("u", "ada")).await.unwrap();
    assert_eq!(skipped.rows_affected, 0);
    assert_eq!(skipped.last_insert_id, None);

    let inserted = db.insert(upsert_update("u", "bob")).await.unwrap();
    assert_eq!(inserted.last_insert_id, Some(2));

    let no_rowid = db.insert(insert("w", "ada")).await.unwrap();
    assert_eq!(no_rowid.rows_affected, 1);
    assert_eq!(no_rowid.last_insert_id, None);
}

/// PostgreSQL reports no insert id.
#[cfg(any(feature = "sqlx-postgres", feature = "diesel-postgres"))]
async fn postgres_insert_ids<D: Insertable + RawExecutable>(mut db: D, table: &str) {
    db.execute_raw(&format!("DROP TABLE IF EXISTS {table}"))
        .await
        .unwrap();
    db.execute_raw(&format!(
        "CREATE TABLE {table} (id SERIAL PRIMARY KEY, name VARCHAR(32) UNIQUE, n INT)"
    ))
    .await
    .unwrap();

    let first = db.insert(insert(table, "ada")).await.unwrap();
    assert_eq!((first.rows_affected, first.last_insert_id), (1, None));

    let skipped = db.insert(upsert_nothing(table, "ada")).await.unwrap();
    assert_eq!((skipped.rows_affected, skipped.last_insert_id), (0, None));

    db.execute_raw(&format!("DROP TABLE {table}"))
        .await
        .unwrap();
}

#[cfg(any(feature = "sqlx-mysql", feature = "diesel-mysql"))]
async fn mysql_insert_ids<D: Insertable + RawExecutable>(mut db: D, table: &str) {
    db.execute_raw(&format!("DROP TABLE IF EXISTS {table}"))
        .await
        .unwrap();
    db.execute_raw(&format!(
        "CREATE TABLE {table} (id INT AUTO_INCREMENT PRIMARY KEY, name VARCHAR(32) UNIQUE, n INT)"
    ))
    .await
    .unwrap();

    for (name, id) in [("ada", 1), ("bob", 2)] {
        let result = db.insert(insert(table, name)).await.unwrap();
        assert_eq!(result.last_insert_id, Some(id));
    }

    db.execute_raw(&format!("DROP TABLE {table}"))
        .await
        .unwrap();
}

/// Reads a server URL. Returns `None` to skip the test locally; panics in CI.
fn server_url(var: &str) -> Option<String> {
    let url = std::env::var(var).ok();
    if url.is_none() {
        assert!(std::env::var_os("CI").is_none(), "{var} must be set in CI");
        eprintln!("skipping test: {var} is not set");
    }
    url
}

// -------------------- SQLx --------------------

#[cfg(feature = "sqlx-sqlite")]
#[tokio::test]
async fn sqlx_sqlite() {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .min_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await
        .unwrap();

    sqlite_insert_ids(pool).await;
}

#[cfg(feature = "sqlx-postgres")]
#[tokio::test]
async fn sqlx_postgres() {
    let Some(url) = server_url("SQLX_POSTGRES_URL") else {
        return;
    };
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    postgres_insert_ids(pool, "sqlx_pg_insert_id").await;
}

#[cfg(feature = "sqlx-mysql")]
#[tokio::test]
async fn sqlx_mysql() {
    let Some(url) = server_url("SQLX_MYSQL_URL") else {
        return;
    };
    // One connection, as the Diesel test uses.
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    mysql_insert_ids(pool, "sqlx_my_insert_id").await;
}

// -------------------- Diesel Async --------------------

#[cfg(feature = "diesel-sqlite")]
#[tokio::test]
async fn diesel_sqlite() {
    use diesel_async::pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool};
    use unidatabase::adapters::diesel::DieselSqliteRawConnection;

    let manager = AsyncDieselConnectionManager::<DieselSqliteRawConnection>::new(":memory:");
    let pool = Pool::builder(manager).max_size(1).build().unwrap();

    sqlite_insert_ids(pool).await;
}

#[cfg(feature = "diesel-postgres")]
#[tokio::test]
async fn diesel_postgres() {
    use diesel_async::pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool};
    use unidatabase::adapters::diesel::DieselPostgresRawConnection;

    let Some(url) = server_url("DIESEL_POSTGRES_URL") else {
        return;
    };
    let manager = AsyncDieselConnectionManager::<DieselPostgresRawConnection>::new(url);
    let pool = Pool::builder(manager).max_size(1).build().unwrap();
    postgres_insert_ids(pool, "diesel_pg_insert_id").await;
}

#[cfg(feature = "diesel-mysql")]
#[tokio::test]
async fn diesel_mysql() {
    use diesel_async::pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool};
    use unidatabase::adapters::diesel::DieselMySqlRawConnection;

    let Some(url) = server_url("DIESEL_MYSQL_URL") else {
        return;
    };
    let manager = AsyncDieselConnectionManager::<DieselMySqlRawConnection>::new(url);
    let pool = Pool::builder(manager).max_size(1).build().unwrap();
    mysql_insert_ids(pool, "diesel_my_insert_id").await;
}
