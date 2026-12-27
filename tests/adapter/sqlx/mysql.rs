#![cfg(feature = "sqlx-mysql")]

use std::time::Duration;

use ::sqlx::{Connection, MySqlConnection, MySqlPool, mysql::MySqlPoolOptions};
use unidatabase::*;

use crate::common::{self, mysql as suite};

// -------------------- Setup --------------------

/// One connection, so that session state is visible to the next statement.
async fn pool() -> Option<MySqlPool> {
    let url = common::server_url("SQLX_MYSQL_URL")?;
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&url)
        .await
        .expect("connect to the test database");

    Some(pool)
}

#[test]
fn identity() {
    common::assert_identity::<MySqlPool>(Adapter::Sqlx, Dialect::MySql);
}

// -------------------- Capabilities --------------------

#[tokio::test]
async fn search() {
    if let Some(mut db) = pool().await {
        suite::search(&mut db, "sqlx_my_search").await;
    }
}

#[tokio::test]
async fn insert() {
    if let Some(mut db) = pool().await {
        suite::insert(&mut db, "sqlx_my_insert").await;
    }
}

#[tokio::test]
async fn update() {
    if let Some(mut db) = pool().await {
        suite::update(&mut db, "sqlx_my_update").await;
    }
}

#[tokio::test]
async fn delete() {
    if let Some(mut db) = pool().await {
        suite::delete(&mut db, "sqlx_my_delete").await;
    }
}

#[tokio::test]
async fn sql() {
    if let Some(mut db) = pool().await {
        suite::sql(&mut db, "sqlx_my_sql").await;
    }
}

#[tokio::test]
async fn create_table() {
    if let Some(mut db) = pool().await {
        suite::create_table(&mut db, "sqlx_my_create_table").await;
    }
}

#[tokio::test]
async fn drop_table() {
    if let Some(mut db) = pool().await {
        suite::drop_table(&mut db, "sqlx_my_drop_table").await;
    }
}

#[tokio::test]
async fn alter_table() {
    if let Some(mut db) = pool().await {
        suite::alter_table(&mut db, "sqlx_my_alter_table").await;
    }
}

#[tokio::test]
async fn create_index() {
    if let Some(mut db) = pool().await {
        suite::create_index(&mut db, "sqlx_my_create_index").await;
    }
}

#[tokio::test]
async fn drop_index() {
    if let Some(mut db) = pool().await {
        suite::drop_index(&mut db, "sqlx_my_drop_index").await;
    }
}

#[tokio::test]
async fn create_view() {
    if let Some(mut db) = pool().await {
        suite::create_view(&mut db, "sqlx_my_create_view").await;
    }
}

#[tokio::test]
async fn drop_view() {
    if let Some(mut db) = pool().await {
        suite::drop_view(&mut db, "sqlx_my_drop_view").await;
    }
}

#[tokio::test]
async fn create_schema() {
    if let Some(mut db) = pool().await {
        suite::create_schema(&mut db, "sqlx_my_create_schema").await;
    }
}

#[tokio::test]
async fn drop_schema() {
    if let Some(mut db) = pool().await {
        suite::drop_schema(&mut db, "sqlx_my_drop_schema").await;
    }
}

#[tokio::test]
async fn values() {
    if let Some(mut db) = pool().await {
        suite::values(&mut db, "sqlx_my_values").await;
    }
}

// -------------------- Transactions --------------------

#[tokio::test]
async fn transactions_on_every_executor() {
    let Some(mut pool) = pool().await else { return };
    suite::transactions(&mut pool, "sqlx_my_pool").await;

    {
        let mut pooled = Poolable::acquire(&pool).await.unwrap();
        suite::transactions(&mut pooled, "sqlx_my_pooled").await;

        // Inside a SQLx transaction, ours become savepoints.
        let mut transaction = pooled.begin().await.unwrap();
        suite::transactions(&mut transaction, "sqlx_my_transaction").await;
        transaction.rollback().await.unwrap();
    }

    let url = common::server_url("SQLX_MYSQL_URL").unwrap();
    let mut plain = MySqlConnection::connect(&url).await.unwrap();
    suite::transactions(&mut plain, "sqlx_my_connection").await;
}

// -------------------- Pooling --------------------

#[tokio::test]
async fn pooling() {
    if let Some(pool) = pool().await {
        common::pooling(&pool).await;
    }
}

// -------------------- Migrations --------------------

#[tokio::test]
async fn migrations() {
    if let Some(mut db) = pool().await {
        common::migration_lifecycle(&mut db, "sqlx_my").await;
        suite::failed_migration(&mut db, "sqlx_my").await;
    }
}

// -------------------- SQLx specifics --------------------

/// SQLx knows the column's declared type, so booleans keep their variant.
#[tokio::test]
async fn booleans() {
    let Some(mut db) = pool().await else { return };

    db.execute_sql("CREATE TEMPORARY TABLE t (ok BOOLEAN)")
        .await
        .unwrap();
    db.execute_sql("INSERT INTO t VALUES (TRUE)").await.unwrap();

    let rows: Vec<(Value,)> = db.execute_search("SELECT ok FROM t").await.unwrap();
    assert_eq!(rows, [(Value::Bool(true),)]);
}

/// The server sends an explicit id back in its reply.
#[tokio::test]
async fn explicit_ids() {
    let Some(mut db) = pool().await else { return };

    db.execute_sql("CREATE TEMPORARY TABLE t (id INT AUTO_INCREMENT PRIMARY KEY)")
        .await
        .unwrap();

    let result = db
        .execute_insert("INSERT INTO t (id) VALUES (50)")
        .await
        .unwrap();
    assert_eq!(result.last_insert_id, Some(50));
}
