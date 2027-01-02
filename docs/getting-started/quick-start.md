---
title: Quick start
description: Create a table, add a row and read it back.
icon: play
---

This program uses SQLite in memory, so there is nothing to set up.

<Steps>
  <Step title="Add the crates">

  ```toml title="Cargo.toml"
  [dependencies]
  unidatabase = { version = "=0.2.0", features = ["sqlx-sqlite"] }
  uniquery = "0.3"
  sqlx = { version = "0.8", features = ["runtime-tokio", "sqlite"] }
  tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
  ```

  </Step>
  <Step title="Write the program">

  ```rust
  use sqlx::sqlite::SqlitePoolOptions;
  use unidatabase::{adapter::sqlx::SqlxError, *};
  use uniquery::{Insert, Select, col};

  #[tokio::main]
  async fn main() -> Result<(), SqlxError> {
      // Created with SQLx, as usual. An in-memory database belongs to one
      // connection, so there must not be a second one.
      let mut db = SqlitePoolOptions::new()
          .max_connections(1)
          .connect("sqlite::memory:")
          .await?;

      // SQL written by hand.
      db.execute_sql("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL)")
          .await?;

      // A query built with Uniquery.
      Insert::into("users")
          .columns(("id", "name"))
          .values((1, "Ada"))
          .execute(&mut db)
          .await?;

      // Rows become tuples, or structs of your own.
      let users: Vec<(i64, String)> = Select::from("users")
          .select(("id", "name"))
          .where_(col("id").eq(1))
          .execute(&mut db)
          .await?;

      assert_eq!(users, [(1, "Ada".to_owned())]);
      Ok(())
  }
  ```

  </Step>
  <Step title="Run it">

  ```bash
  cargo run
  ```

  It prints nothing if everything worked.

  </Step>
</Steps>

## What happened

- **You created the pool with SQLx.** Unidatabase never opens or configures a database. It adds methods to what your driver gives you.
- **`execute_sql` ran SQL** as you wrote it.
- **`Insert` and `Select` compiled themselves** for SQLite, because that is what `db` is. On PostgreSQL, the same code would send PostgreSQL's SQL.

Next, see [how it works](./how-it-works.md), or go straight to [running queries](../guides/running-queries.md).

A longer program, with a small user repository, is in [`examples/users.rs`](https://github.com/joatloa/unidatabase/blob/main/crates/unidatabase/examples/users.rs).
