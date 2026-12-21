use sqlx::sqlite::SqlitePoolOptions;
use unidatabase::{
    DatabaseValue, Transactionable,
    adapters::sqlx::{SqlxSqliteError, SqlxSqlitePool},
    capabilities::{Deletable, Insertable, RawExecutable, Searchable},
};
use uniquery::{
    builder::{DeleteQueryBuilder, InsertQueryBuilder, SelectQueryBuilder},
    node::{expression::Operator, reference::col, value::val},
};

// -------------------- Library code --------------------

pub struct UserRepository<DB> {
    db: DB,
}

impl<DB> UserRepository<DB> {
    pub fn new(db: DB) -> Self {
        Self { db }
    }
}

impl<DB, E> UserRepository<DB>
where
    DB: Insertable<Error = E>
        + Searchable<Error = E>
        + Deletable<Error = E>
        + Transactionable<Error = E>,
    DB::Transaction: Insertable<Error = E>,
{
    pub async fn create_user(&mut self, name: &str, age: i64) -> Result<(), E> {
        let insert = InsertQueryBuilder::into("users")
            .columns(["name", "age"])
            .values_row([val(name), val(age)])
            .into_operation_node();

        self.db.insert(insert).await?;

        Ok(())
    }

    pub async fn find_user(&mut self, id: i64) -> Result<Option<DB::Row>, E> {
        let select = SelectQueryBuilder::new()
            .select_many(["id", "name", "age"])
            .from("users")
            .where_compare(col("id"), Operator::Eq, val(id))
            .into_operation_node();

        let mut rows = self.db.search(select).await?;

        Ok(rows.pop())
    }

    pub async fn delete_user(&mut self, id: i64) -> Result<(), E> {
        let delete = DeleteQueryBuilder::from("users")
            .where_compare(col("id"), Operator::Eq, val(id))
            .into_operation_node();

        self.db.delete(delete).await?;

        Ok(())
    }

    pub async fn create_user_transactionally(&mut self, name: &str, age: i64) -> Result<(), E> {
        let insert = InsertQueryBuilder::into("users")
            .columns(["name", "age"])
            .values_row([val(name), val(age)])
            .into_operation_node();

        self.db
            .transaction(|transaction| {
                Box::pin(async move {
                    transaction.insert(insert).await?;
                    Ok(())
                })
            })
            .await
    }
}

// -------------------- Some Consumer --------------------

#[tokio::main]
async fn main() -> Result<(), SqlxSqliteError> {
    // The consumer builds the database with SQLx; Unidatabase only adapts it.
    let mut pool: SqlxSqlitePool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;

    pool.execute_raw(
        "CREATE TABLE users (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            age INTEGER NOT NULL
        )",
    )
    .await?;

    let mut users = UserRepository::new(pool);

    // Create without an explicit transaction
    users.create_user("Ada", 37).await?;

    // Create inside a transaction
    users.create_user_transactionally("Grace", 85).await?;

    // Find
    let ada = users.find_user(1).await?.expect("Ada not found");
    let grace = users.find_user(2).await?.expect("Grace not found");

    assert_eq!(ada.get("name"), Some(&DatabaseValue::String("Ada".into())));
    assert_eq!(
        grace.get("name"),
        Some(&DatabaseValue::String("Grace".into()))
    );

    println!("Found Ada: {:#?}\n", ada);
    println!("Found Grace: {:#?}", grace);

    // Delete
    users.delete_user(1).await?;

    assert!(users.find_user(1).await?.is_none());

    println!("Ada deleted successfully.");

    Ok(())
}
