#![cfg(feature = "sqlx-sqlite")]

use unidatabase::{
    DatabaseValue, Transactional,
    adapters::sqlx::SqlxSqlitePool,
    capabilities::{Insertable, Searchable},
};
use uniquery::{
    builder::{InsertQueryBuilder, SelectQueryBuilder},
    node::{expression::Operator, reference::col, value::val},
};

#[tokio::test]
async fn sqlx_sqlite_executes_uniquery_insert_and_dynamic_select() {
    let mut pool = SqlxSqlitePool::in_memory().await.unwrap();
    pool.execute_raw(
        "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, age INTEGER NOT NULL)",
    ).await.unwrap();

    let insert = InsertQueryBuilder::into("users")
        .columns(["name", "age"])
        .values_row([val("Ada"), val(37_i64)])
        .into_operation_node();
    let inserted = pool.insert(insert).await.unwrap();
    assert_eq!(inserted.rows_affected, 1);
    assert_eq!(inserted.last_insert_id, Some(1));

    let select = SelectQueryBuilder::new()
        .select_many(["id", "name", "age"])
        .from("users")
        .where_compare(col("id"), Operator::Eq, val(1_i64))
        .into_operation_node();
    let rows = pool.search(select).await.unwrap();

    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].get("name"),
        Some(&DatabaseValue::String("Ada".into()))
    );
    assert_eq!(rows[0].get("age"), Some(&DatabaseValue::Int(37)));
}

#[tokio::test]
async fn sqlx_sqlite_transaction_rolls_back() {
    let mut pool = SqlxSqlitePool::in_memory().await.unwrap();
    pool.execute_raw("CREATE TABLE events (id INTEGER PRIMARY KEY, label TEXT NOT NULL)")
        .await
        .unwrap();

    let outcome = pool
        .transaction(async |transaction| {
            let insert = InsertQueryBuilder::into("events")
                .columns(["label"])
                .values_row([val("temporary")])
                .into_operation_node();
            transaction.insert(insert).await?;
            Err::<(), _>(
                unidatabase::adapters::sqlx::SqlxSqliteError::UnsupportedValue(
                    "force rollback in integration test".into(),
                ),
            )
        })
        .await;
    assert!(outcome.is_err());

    let select = SelectQueryBuilder::new()
        .select_all()
        .from("events")
        .into_operation_node();
    assert!(pool.search(select).await.unwrap().is_empty());
}

#[tokio::test]
async fn sqlx_sqlite_transaction_commits_on_ok() {
    let mut pool = SqlxSqlitePool::in_memory().await.unwrap();
    pool.execute_raw("CREATE TABLE events (id INTEGER PRIMARY KEY, label TEXT NOT NULL)")
        .await
        .unwrap();

    pool.transaction(async |transaction| {
        let insert = InsertQueryBuilder::into("events")
            .columns(["label"])
            .values_row([val("committed")])
            .into_operation_node();
        transaction.insert(insert).await?;
        Ok(())
    })
    .await
    .unwrap();

    let rows = pool
        .search(
            SelectQueryBuilder::new()
                .select_all()
                .from("events")
                .into_operation_node(),
        )
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
}

#[tokio::test]
async fn sqlx_sqlite_rejects_uniquery_immediate_values() {
    let mut pool = SqlxSqlitePool::in_memory().await.unwrap();
    pool.execute_raw("CREATE TABLE users (id INTEGER PRIMARY KEY)")
        .await
        .unwrap();

    let mut immediate = val(1_i64);
    immediate.immediate = Some(true);
    let select = SelectQueryBuilder::new()
        .select_all()
        .from("users")
        .where_compare(col("id"), Operator::Eq, immediate)
        .into_operation_node();

    assert!(pool.search(select).await.is_err());
}
