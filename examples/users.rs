//! A user repository written against Unidatabase's capabilities, and an
//! application that runs it on SQLite through SQLx.
//!
//! ```text
//! cargo run --example users --features sqlx-sqlite
//! ```

use sqlx::sqlite::SqlitePoolOptions;
use unidatabase::{adapter::sqlx::SqlxError, *};
use uniquery::{Delete, Insert, Select, Update, col, val};

// -------------------- Library code --------------------

#[derive(Debug, PartialEq)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub age: i64,
}

impl FromRow for User {
    fn from_row(row: DynamicRow) -> Result<Self, DecodeError> {
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            age: row.try_get("age")?,
        })
    }
}

pub struct UserRepository<D> {
    db: D,
}

impl<D> UserRepository<D>
where
    D: ExecuteSearch + ExecuteInsert + ExecuteUpdate + ExecuteDelete + Transactionable,
    D::Target: SqlTarget,
    D::Transaction: ExecuteInsert,
{
    pub fn new(db: D) -> Self {
        Self { db }
    }

    /// Returns `false` if the name is already taken.
    pub async fn add(&mut self, name: &str, age: i64) -> Result<bool, D::Error> {
        let result = Insert::into("users")
            .columns(("name", "age"))
            .values((name.to_owned(), age))
            .execute(&mut self.db)
            .await;

        match result {
            Ok(_) => Ok(true),
            Err(error) if error.constraint() == Some(ConstraintKind::Unique) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Adds every user, or none of them.
    pub async fn add_all(&mut self, users: Vec<(String, i64)>) -> Result<(), D::Error> {
        self.db
            .transaction(|tx| {
                Box::pin(async move {
                    for user in users {
                        Insert::into("users")
                            .columns(("name", "age"))
                            .values(user)
                            .execute(tx)
                            .await?;
                    }
                    Ok(())
                })
            })
            .await
    }

    pub async fn find(&mut self, id: i64) -> Result<Option<User>, D::Error> {
        let mut users: Vec<User> = Select::from("users")
            .select(("id", "name", "age"))
            .where_(col("id").eq(val(id)))
            .execute(&mut self.db)
            .await?;

        Ok(users.pop())
    }

    /// Returns `false` if there is no such user.
    pub async fn set_age(&mut self, id: i64, age: i64) -> Result<bool, D::Error> {
        let result = Update::table("users")
            .set("age", age)
            .where_(col("id").eq(val(id)))
            .execute(&mut self.db)
            .await?;

        Ok(result.rows_affected == 1)
    }

    /// Returns `false` if there is no such user.
    pub async fn delete(&mut self, id: i64) -> Result<bool, D::Error> {
        let result = Delete::from("users")
            .where_(col("id").eq(val(id)))
            .execute(&mut self.db)
            .await?;

        Ok(result.rows_affected == 1)
    }
}

/// Schema SQL is not portable, so the library ships it per database.
pub fn sqlite_migrations() -> Vec<Migration> {
    vec![Migration {
        id: "0001_create_users".into(),
        up: "CREATE TABLE users (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE,
                age INTEGER NOT NULL
            )"
        .into(),
        down: Some("DROP TABLE users".into()),
    }]
}

// -------------------- Application code --------------------

#[tokio::main]
async fn main() -> Result<(), SqlxError> {
    let mut pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;

    Migrator::new(sqlite_migrations())
        .expect("migration ids are unique")
        .run(&mut pool)
        .await?;

    let mut users = UserRepository::new(pool);

    assert!(users.add("Ada", 37).await?);
    assert!(!users.add("Ada", 50).await?);

    // The second insert fails, so Grace is rolled back too.
    let batch = vec![("Grace".to_owned(), 85), ("Ada".to_owned(), 1)];
    assert!(users.add_all(batch).await.is_err());

    let batch = vec![("Grace".to_owned(), 85), ("Alan".to_owned(), 41)];
    users.add_all(batch).await?;

    let ada = users.find(1).await?.expect("Ada exists");
    assert_eq!(ada.name, "Ada");
    println!("Found {ada:?}");

    assert!(users.set_age(ada.id, 38).await?);
    assert_eq!(users.find(ada.id).await?.map(|user| user.age), Some(38));

    assert!(users.delete(ada.id).await?);
    assert_eq!(users.find(ada.id).await?, None);
    println!("Deleted {}", ada.name);

    Ok(())
}
