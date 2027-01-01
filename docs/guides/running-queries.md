---
title: Running queries
description: Run SQL written by hand or built with Uniquery, and pass values safely.
icon: terminal
---

## SQL written by hand

Pass the SQL alone, or together with its values:

```rust
use unidatabase::{ExecuteInsert, ExecuteSearch, Sqlite, params};

async fn example<D>(db: &mut D) -> Result<(), D::Error>
where
    D: ExecuteSearch<Target = Sqlite> + ExecuteInsert,
{
    let result = db
        .execute_insert(("INSERT INTO users (name) VALUES (?)", params!["Ada"]))
        .await?;
    println!("{} row added", result.rows_affected);

    let _names: Vec<(String,)> = db
        .execute_search(("SELECT name FROM users WHERE id = ?", params![1_i64]))
        .await?;

    Ok(())
}
```

`params!` takes values of different types. The placeholders are those of the database:

| Database | Placeholders |
|---|---|
| PostgreSQL | `$1`, `$2` |
| MySQL | `?` |
| SQLite | Either |

<Callout type="danger" title="Never put user input into the SQL text">
Always pass it as a parameter. Text that is glued into SQL lets attackers run statements of their own.
</Callout>

## Queries from Uniquery

Builders of [Uniquery](https://joatloa.github.io/uniquery/) have an `execute` method. They choose the right placeholders and quotes for the database:

```rust
use unidatabase::{ExecuteUpdate, Sqlite, Updatable};
use uniquery::{Update, col};

/// Returns whether there is such a user.
async fn rename<D>(db: &mut D, id: i64, name: &str) -> Result<bool, D::Error>
where
    D: ExecuteUpdate<Target = Sqlite>,
{
    let result = Update::table("users")
        .set("name", name)
        .where_(col("id").eq(id))
        .execute(db)
        .await?;

    Ok(result.rows_affected == 1)
}
```

`execute` comes from the input traits, such as `Updatable` here. If Rust can't find it, import the trait, or everything with `use unidatabase::*`.

## Get rows back from a change

PostgreSQL and SQLite can return the rows that they changed, for example to tell you a new ID. Add `RETURNING`, and use the `_returning` method:

```rust
use unidatabase::{ExecuteInsert, Insertable, Sqlite};
use uniquery::Insert;

async fn add<D>(db: &mut D, name: &str) -> Result<Vec<(i64,)>, D::Error>
where
    D: ExecuteInsert<Target = Sqlite>,
{
    Insert::into("users")
        .columns("name")
        .values(name)
        .returning("id")
        .execute_returning(db)
        .await
}
```

The plain `execute` throws such rows away.

**MySQL has no `RETURNING`**, so these methods don't compile for it. Run `SELECT LAST_INSERT_ID()` on the same connection after the insert, for example in a [transaction](./transactions.md). Or create the ID in your code, as with a UUID.

**MariaDB** uses the MySQL adapters, and has `RETURNING` for some statements. Run those with `execute_sql_returning`, which always exists.

## Use a shared pool

Methods take `&mut`, but a pool is often shared. A reference to a pool works too, with no need to clone it:

```rust
use sqlx::SqlitePool;
use unidatabase::{ExecuteSearch, adapter::sqlx::SqlxError};

async fn count(pool: &SqlitePool) -> Result<i64, SqlxError> {
    let mut db = pool;
    let (count,) = db.execute_search_one("SELECT COUNT(*) FROM users").await?;
    Ok(count)
}
```

Each statement may then run on a different connection. If several have to use the same one, take it with `Poolable::acquire`, or start a [transaction](./transactions.md).
