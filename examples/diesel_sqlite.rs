use unidatabase::{
    DatabaseValue, Transactional,
    adapters::diesel::{DieselSqliteError, DieselSqlitePool},
    capabilities::{Insertable, Searchable},
};
use uniquery::{
    builder::{InsertQueryBuilder, SelectQueryBuilder},
    node::{expression::Operator, reference::col, value::val},
};

#[tokio::main]
async fn main() -> Result<(), DieselSqliteError> {
    let mut pool = DieselSqlitePool::in_memory().await?;

    // ----- Schema Setup
    pool.execute_raw(
        "CREATE TABLE users (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            age INTEGER NOT NULL
        )",
    )
    .await?;

    // ----- Insert
    let insert = InsertQueryBuilder::into("users")
        .columns(["name", "age"])
        .values_row([val("Ada"), val(37_i64)])
        .into_operation_node();

    let inserted = pool.insert(insert).await?;
    assert_eq!(inserted.rows_affected, 1);
    println!("Inserted rows: {}", inserted.rows_affected);

    // ----- Search
    let select = SelectQueryBuilder::new()
        .select_many(["id", "name", "age"])
        .from("users")
        .where_compare(col("id"), Operator::Eq, val(1_i64))
        .into_operation_node();

    let rows = pool.search(select).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].get("name"),
        Some(&DatabaseValue::String("Ada".into()))
    );
    assert_eq!(rows[0].get("age"), Some(&DatabaseValue::Int(37)));
    println!("Selected row: {:?}", rows[0]);

    // ----- Transaction Commit
    pool.execute_raw(
        "CREATE TABLE events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            label TEXT NOT NULL
        )",
    )
    .await?;

    pool.transaction(async |connection| {
        let insert = InsertQueryBuilder::into("events")
            .columns(["label"])
            .values_row([val("committed")])
            .into_operation_node();

        connection.insert(insert).await?;
        Ok(())
    })
    .await?;

    let committed = pool
        .search(
            SelectQueryBuilder::new()
                .select_all()
                .from("events")
                .into_operation_node(),
        )
        .await?;
    assert_eq!(committed.len(), 1);
    println!("Committed transaction: {:?}", committed[0]);

    // ----- Transaction Rollback
    let rollback = pool
        .transaction(async |connection| {
            let insert = InsertQueryBuilder::into("events")
                .columns(["label"])
                .values_row([val("rolled back")])
                .into_operation_node();

            connection.insert(insert).await?;
            Err::<(), DieselSqliteError>(DieselSqliteError::UnsupportedValue(
                "demonstrating rollback".into(),
            ))
        })
        .await;

    assert!(rollback.is_err());

    let remaining = pool
        .search(
            SelectQueryBuilder::new()
                .select_all()
                .from("events")
                .into_operation_node(),
        )
        .await?;
    assert_eq!(remaining.len(), 1);
    println!("Rows after rollback: {}", remaining.len());

    Ok(())
}
