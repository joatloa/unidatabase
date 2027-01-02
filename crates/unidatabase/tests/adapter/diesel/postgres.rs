#![cfg(feature = "diesel-postgres")]

use std::time::Duration;

use deadpool::Runtime;

// `AsyncConnection` is not imported: its `transaction` would be ambiguous with
// `Transactionable::transaction`.
use diesel_async::pooled_connection::AsyncDieselConnectionManager;
use unidatabase::adapter::diesel::postgres::{PgConnection, PgPool};
use unidatabase::*;

use crate::common::{self, postgres as suite};

// -------------------- Setup --------------------

fn manager() -> Option<AsyncDieselConnectionManager<PgConnection>> {
    let url = common::server_url("DIESEL_POSTGRES_URL")?;

    Some(AsyncDieselConnectionManager::new(url))
}

/// One connection, so that session state is visible to the next statement.
fn pool() -> Option<PgPool> {
    Some(PgPool::builder(manager()?).max_size(1).build().unwrap())
}

#[test]
fn identity() {
    common::assert_identity::<PgPool>(Adapter::Diesel, Dialect::Postgres);
}

// -------------------- Capabilities --------------------

#[tokio::test]
async fn search() {
    if let Some(mut db) = pool() {
        suite::search(&mut db, "diesel_pg_search").await;
    }
}

#[tokio::test]
async fn insert() {
    if let Some(mut db) = pool() {
        suite::insert(&mut db, "diesel_pg_insert").await;
    }
}

#[tokio::test]
async fn update() {
    if let Some(mut db) = pool() {
        suite::update(&mut db, "diesel_pg_update").await;
    }
}

#[tokio::test]
async fn delete() {
    if let Some(mut db) = pool() {
        suite::delete(&mut db, "diesel_pg_delete").await;
    }
}

#[tokio::test]
async fn sql() {
    if let Some(mut db) = pool() {
        suite::sql(&mut db, "diesel_pg_sql").await;
    }
}

#[tokio::test]
async fn merge() {
    if let Some(mut db) = pool() {
        suite::merge(&mut db, "diesel_pg_merge").await;
    }
}

#[tokio::test]
async fn create_table() {
    if let Some(mut db) = pool() {
        suite::create_table(&mut db, "diesel_pg_create_table").await;
    }
}

#[tokio::test]
async fn drop_table() {
    if let Some(mut db) = pool() {
        suite::drop_table(&mut db, "diesel_pg_drop_table").await;
    }
}

#[tokio::test]
async fn alter_table() {
    if let Some(mut db) = pool() {
        suite::alter_table(&mut db, "diesel_pg_alter_table").await;
    }
}

#[tokio::test]
async fn create_index() {
    if let Some(mut db) = pool() {
        suite::create_index(&mut db, "diesel_pg_create_index").await;
    }
}

#[tokio::test]
async fn drop_index() {
    if let Some(mut db) = pool() {
        suite::drop_index(&mut db, "diesel_pg_drop_index").await;
    }
}

#[tokio::test]
async fn create_view() {
    if let Some(mut db) = pool() {
        suite::create_view(&mut db, "diesel_pg_create_view").await;
    }
}

#[tokio::test]
async fn drop_view() {
    if let Some(mut db) = pool() {
        suite::drop_view(&mut db, "diesel_pg_drop_view").await;
    }
}

#[tokio::test]
async fn refresh_materialized_view() {
    if let Some(mut db) = pool() {
        suite::refresh_materialized_view(&mut db, "diesel_pg_refresh_materialized_view").await;
    }
}

#[tokio::test]
async fn create_schema() {
    if let Some(mut db) = pool() {
        suite::create_schema(&mut db, "diesel_pg_create_schema").await;
    }
}

#[tokio::test]
async fn drop_schema() {
    if let Some(mut db) = pool() {
        suite::drop_schema(&mut db, "diesel_pg_drop_schema").await;
    }
}

#[tokio::test]
async fn create_type() {
    if let Some(mut db) = pool() {
        suite::create_type(&mut db, "diesel_pg_create_type").await;
    }
}

#[tokio::test]
async fn drop_type() {
    if let Some(mut db) = pool() {
        suite::drop_type(&mut db, "diesel_pg_drop_type").await;
    }
}

#[tokio::test]
async fn alter_type() {
    if let Some(mut db) = pool() {
        suite::alter_type(&mut db, "diesel_pg_alter_type").await;
    }
}

#[tokio::test]
async fn values() {
    if let Some(mut db) = pool() {
        suite::values(&mut db, "diesel_pg_values").await;
    }
}

// -------------------- Transactions --------------------

#[tokio::test]
async fn transactions_on_every_executor() {
    let Some(mut pool) = pool() else { return };
    suite::transactions(&mut pool, "diesel_pg_pool").await;

    {
        let mut pooled = Poolable::acquire(&pool).await.unwrap();
        suite::transactions(&mut pooled, "diesel_pg_pooled").await;
    }

    let url = common::server_url("DIESEL_POSTGRES_URL").unwrap();
    let mut plain = <PgConnection as diesel_async::AsyncConnection>::establish(&url)
        .await
        .unwrap();
    suite::transactions(&mut plain, "diesel_pg_connection").await;
}

// -------------------- Pooling --------------------

#[tokio::test]
async fn pooling() {
    let Some(manager) = manager() else { return };

    // Give up at once when the only connection is taken.
    let pool = PgPool::builder(manager)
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
        common::migration_lifecycle(&mut db, "diesel_pg").await;
        suite::failed_migration(&mut db, "diesel_pg").await;
    }
}

// -------------------- Diesel specifics --------------------

#[tokio::test]
async fn numeric_text() {
    if let Some(mut db) = pool() {
        suite::numeric_text(&mut db).await;
    }
}

/// Diesel cannot tell an enum from any other custom type.
#[tokio::test]
async fn enums_need_a_cast() {
    let Some(mut db) = pool() else { return };

    db.execute_sql("DROP TYPE IF EXISTS diesel_mood")
        .await
        .unwrap();
    db.execute_sql("CREATE TYPE diesel_mood AS ENUM ('ok', 'sad')")
        .await
        .unwrap();

    let plain = db
        .execute_search::<DynamicRow>("SELECT 'ok'::diesel_mood")
        .await;
    assert_eq!(plain.unwrap_err().kind(), ErrorKind::Unsupported);

    let cast: Vec<(String,)> = db
        .execute_search("SELECT 'ok'::diesel_mood::text")
        .await
        .unwrap();
    assert_eq!(cast, [("ok".to_owned(),)]);

    db.execute_sql("DROP TYPE diesel_mood").await.unwrap();
}
