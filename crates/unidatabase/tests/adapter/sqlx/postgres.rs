#![cfg(feature = "sqlx-postgres")]

use std::time::Duration;

use ::sqlx::{Connection, PgConnection, PgPool, postgres::PgPoolOptions};
use unidatabase::*;

use crate::common::{self, postgres as suite};

// -------------------- Setup --------------------

/// One connection, so that session state is visible to the next statement.
async fn pool() -> Option<PgPool> {
    let url = common::server_url("SQLX_POSTGRES_URL")?;
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&url)
        .await
        .expect("connect to the test database");

    Some(pool)
}

#[test]
fn identity() {
    common::assert_identity::<PgPool>(Adapter::Sqlx, Dialect::Postgres);
}

// -------------------- Capabilities --------------------

#[tokio::test]
async fn search() {
    if let Some(mut db) = pool().await {
        suite::search(&mut db, "sqlx_pg_search").await;
    }
}

#[tokio::test]
async fn insert() {
    if let Some(mut db) = pool().await {
        suite::insert(&mut db, "sqlx_pg_insert").await;
    }
}

#[tokio::test]
async fn update() {
    if let Some(mut db) = pool().await {
        suite::update(&mut db, "sqlx_pg_update").await;
    }
}

#[tokio::test]
async fn delete() {
    if let Some(mut db) = pool().await {
        suite::delete(&mut db, "sqlx_pg_delete").await;
    }
}

#[tokio::test]
async fn sql() {
    if let Some(mut db) = pool().await {
        suite::sql(&mut db, "sqlx_pg_sql").await;
    }
}

#[tokio::test]
async fn merge() {
    if let Some(mut db) = pool().await {
        suite::merge(&mut db, "sqlx_pg_merge").await;
    }
}

#[tokio::test]
async fn create_table() {
    if let Some(mut db) = pool().await {
        suite::create_table(&mut db, "sqlx_pg_create_table").await;
    }
}

#[tokio::test]
async fn drop_table() {
    if let Some(mut db) = pool().await {
        suite::drop_table(&mut db, "sqlx_pg_drop_table").await;
    }
}

#[tokio::test]
async fn alter_table() {
    if let Some(mut db) = pool().await {
        suite::alter_table(&mut db, "sqlx_pg_alter_table").await;
    }
}

#[tokio::test]
async fn create_index() {
    if let Some(mut db) = pool().await {
        suite::create_index(&mut db, "sqlx_pg_create_index").await;
    }
}

#[tokio::test]
async fn drop_index() {
    if let Some(mut db) = pool().await {
        suite::drop_index(&mut db, "sqlx_pg_drop_index").await;
    }
}

#[tokio::test]
async fn create_view() {
    if let Some(mut db) = pool().await {
        suite::create_view(&mut db, "sqlx_pg_create_view").await;
    }
}

#[tokio::test]
async fn drop_view() {
    if let Some(mut db) = pool().await {
        suite::drop_view(&mut db, "sqlx_pg_drop_view").await;
    }
}

#[tokio::test]
async fn refresh_materialized_view() {
    if let Some(mut db) = pool().await {
        suite::refresh_materialized_view(&mut db, "sqlx_pg_refresh_materialized_view").await;
    }
}

#[tokio::test]
async fn create_schema() {
    if let Some(mut db) = pool().await {
        suite::create_schema(&mut db, "sqlx_pg_create_schema").await;
    }
}

#[tokio::test]
async fn drop_schema() {
    if let Some(mut db) = pool().await {
        suite::drop_schema(&mut db, "sqlx_pg_drop_schema").await;
    }
}

#[tokio::test]
async fn create_type() {
    if let Some(mut db) = pool().await {
        suite::create_type(&mut db, "sqlx_pg_create_type").await;
    }
}

#[tokio::test]
async fn drop_type() {
    if let Some(mut db) = pool().await {
        suite::drop_type(&mut db, "sqlx_pg_drop_type").await;
    }
}

#[tokio::test]
async fn alter_type() {
    if let Some(mut db) = pool().await {
        suite::alter_type(&mut db, "sqlx_pg_alter_type").await;
    }
}

#[tokio::test]
async fn values() {
    if let Some(mut db) = pool().await {
        suite::values(&mut db, "sqlx_pg_values").await;
    }
}

// -------------------- Transactions --------------------

#[tokio::test]
async fn transactions_on_every_executor() {
    let Some(mut pool) = pool().await else { return };
    suite::transactions(&mut pool, "sqlx_pg_pool").await;

    {
        let mut pooled = Poolable::acquire(&pool).await.unwrap();
        suite::transactions(&mut pooled, "sqlx_pg_pooled").await;

        // Inside a SQLx transaction, ours become savepoints.
        let mut transaction = pooled.begin().await.unwrap();
        suite::transactions(&mut transaction, "sqlx_pg_transaction").await;
        transaction.rollback().await.unwrap();
    }

    let url = common::server_url("SQLX_POSTGRES_URL").unwrap();
    let mut plain = PgConnection::connect(&url).await.unwrap();
    suite::transactions(&mut plain, "sqlx_pg_connection").await;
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
        common::migration_lifecycle(&mut db, "sqlx_pg").await;
        suite::failed_migration(&mut db, "sqlx_pg").await;
    }
}

// -------------------- SQLx specifics --------------------

#[tokio::test]
async fn numeric_text() {
    if let Some(mut db) = pool().await {
        suite::numeric_text(&mut db).await;
    }
}

/// SQLx decodes enums, which arrive as text.
#[tokio::test]
async fn enums() {
    let Some(mut db) = pool().await else { return };

    db.execute_sql("DROP TYPE IF EXISTS sqlx_mood")
        .await
        .unwrap();
    db.execute_sql("CREATE TYPE sqlx_mood AS ENUM ('ok', 'sad')")
        .await
        .unwrap();

    let rows: Vec<(String,)> = db
        .execute_search(("SELECT $1::sqlx_mood", params!["sad"]))
        .await
        .unwrap();
    assert_eq!(rows, [("sad".to_owned(),)]);

    db.execute_sql("DROP TYPE sqlx_mood").await.unwrap();
}
