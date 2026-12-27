#![cfg(feature = "diesel-mysql")]

use std::time::Duration;

use deadpool::Runtime;

// `AsyncConnection` is not imported: its `transaction` would be ambiguous with
// `Transactionable::transaction`.
use diesel_async::pooled_connection::AsyncDieselConnectionManager;
use unidatabase::adapter::diesel::mysql::{MySqlConnection, MySqlPool};
use unidatabase::*;

use crate::common::{self, mysql as suite};

// -------------------- Setup --------------------

fn manager() -> Option<AsyncDieselConnectionManager<MySqlConnection>> {
    let url = common::server_url("DIESEL_MYSQL_URL")?;

    Some(AsyncDieselConnectionManager::new(url))
}

/// One connection, so that session state is visible to the next statement.
fn pool() -> Option<MySqlPool> {
    Some(MySqlPool::builder(manager()?).max_size(1).build().unwrap())
}

#[test]
fn identity() {
    common::assert_identity::<MySqlPool>(Adapter::Diesel, Dialect::MySql);
}

// -------------------- Capabilities --------------------

#[tokio::test]
async fn search() {
    if let Some(mut db) = pool() {
        suite::search(&mut db, "diesel_my_search").await;
    }
}

#[tokio::test]
async fn insert() {
    if let Some(mut db) = pool() {
        suite::insert(&mut db, "diesel_my_insert").await;
    }
}

#[tokio::test]
async fn update() {
    if let Some(mut db) = pool() {
        suite::update(&mut db, "diesel_my_update").await;
    }
}

#[tokio::test]
async fn delete() {
    if let Some(mut db) = pool() {
        suite::delete(&mut db, "diesel_my_delete").await;
    }
}

#[tokio::test]
async fn sql() {
    if let Some(mut db) = pool() {
        suite::sql(&mut db, "diesel_my_sql").await;
    }
}

#[tokio::test]
async fn create_table() {
    if let Some(mut db) = pool() {
        suite::create_table(&mut db, "diesel_my_create_table").await;
    }
}

#[tokio::test]
async fn drop_table() {
    if let Some(mut db) = pool() {
        suite::drop_table(&mut db, "diesel_my_drop_table").await;
    }
}

#[tokio::test]
async fn alter_table() {
    if let Some(mut db) = pool() {
        suite::alter_table(&mut db, "diesel_my_alter_table").await;
    }
}

#[tokio::test]
async fn create_index() {
    if let Some(mut db) = pool() {
        suite::create_index(&mut db, "diesel_my_create_index").await;
    }
}

#[tokio::test]
async fn drop_index() {
    if let Some(mut db) = pool() {
        suite::drop_index(&mut db, "diesel_my_drop_index").await;
    }
}

#[tokio::test]
async fn create_view() {
    if let Some(mut db) = pool() {
        suite::create_view(&mut db, "diesel_my_create_view").await;
    }
}

#[tokio::test]
async fn drop_view() {
    if let Some(mut db) = pool() {
        suite::drop_view(&mut db, "diesel_my_drop_view").await;
    }
}

#[tokio::test]
async fn create_schema() {
    if let Some(mut db) = pool() {
        suite::create_schema(&mut db, "diesel_my_create_schema").await;
    }
}

#[tokio::test]
async fn drop_schema() {
    if let Some(mut db) = pool() {
        suite::drop_schema(&mut db, "diesel_my_drop_schema").await;
    }
}

#[tokio::test]
async fn values() {
    if let Some(mut db) = pool() {
        suite::values(&mut db, "diesel_my_values").await;
    }
}

// -------------------- Transactions --------------------

#[tokio::test]
async fn transactions_on_every_executor() {
    let Some(mut pool) = pool() else { return };
    suite::transactions(&mut pool, "diesel_my_pool").await;

    {
        let mut pooled = Poolable::acquire(&pool).await.unwrap();
        suite::transactions(&mut pooled, "diesel_my_pooled").await;
    }

    let url = common::server_url("DIESEL_MYSQL_URL").unwrap();
    let mut plain = <MySqlConnection as diesel_async::AsyncConnection>::establish(&url)
        .await
        .unwrap();
    suite::transactions(&mut plain, "diesel_my_connection").await;
}

// -------------------- Pooling --------------------

#[tokio::test]
async fn pooling() {
    let Some(manager) = manager() else { return };

    // Give up at once when the only connection is taken.
    let pool = MySqlPool::builder(manager)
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
    if let Some(mut db) = pool() {
        common::migration_lifecycle(&mut db, "diesel_my").await;
        suite::failed_migration(&mut db, "diesel_my").await;
    }
}

// -------------------- Diesel specifics --------------------

/// Diesel does not report that a column is `TINYINT(1)`.
#[tokio::test]
async fn booleans_are_integers() {
    let Some(mut db) = pool() else { return };

    db.execute_sql("CREATE TEMPORARY TABLE t (ok BOOLEAN)")
        .await
        .unwrap();
    db.execute_sql("INSERT INTO t VALUES (TRUE)").await.unwrap();

    let rows: Vec<(Value,)> = db.execute_search("SELECT ok FROM t").await.unwrap();
    assert_eq!(rows, [(Value::Int(1),)]);
}

/// Diesel asks with `LAST_INSERT_ID()`, which knows only generated ids.
#[tokio::test]
async fn explicit_ids() {
    let Some(mut db) = pool() else { return };

    db.execute_sql("CREATE TEMPORARY TABLE t (id INT AUTO_INCREMENT PRIMARY KEY)")
        .await
        .unwrap();

    let result = db
        .execute_insert("INSERT INTO t (id) VALUES (50)")
        .await
        .unwrap();
    assert_eq!(result.last_insert_id, None);
}
