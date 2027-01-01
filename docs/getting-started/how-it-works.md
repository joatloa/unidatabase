---
title: How it works
description: The three ideas behind Unidatabase - executors, inputs and adapters.
icon: lightbulb
---

<Diagram title="Your library talks to Unidatabase, and the adapter to the database">

```mermaid
flowchart LR
  library["<b>Your library</b><br/>says what it needs"]:::yours --> uni["<b>Unidatabase</b><br/>traits, rows, errors"]
  uni --> sqlx["SQLx adapter"] & diesel["Diesel Async<br/>adapter"]
  sqlx & diesel --> db[("SQLite<br/>PostgreSQL<br/>MySQL")]
```

</Diagram>

| Word | Meaning | Example |
|---|---|---|
| **Executor** | Something that can run statements | A pool, a connection, a transaction |
| **Input** | A statement to run | SQL text, a Uniquery `Select` |
| **Adapter** | Makes a driver's types work as executors | The feature `sqlx-postgres` |
| **Target** | The kind of database an executor talks to | `Sqlite`, `Postgres`, `MySql` |

## One trait for each thing you do

Every operation has its own trait, so a function can say exactly what it needs. Each comes as a pair, one for the executor and one for the input:

| You want to | Executor | Input | You get |
|---|---|---|---|
| Read rows | `ExecuteSearch` | `Searchable` | Rows |
| Insert | `ExecuteInsert` | `Insertable` | `InsertResult` |
| Update | `ExecuteUpdate` | `Updatable` | `UpdateResult` |
| Delete | `ExecuteDelete` | `Deletable` | `DeleteResult` |
| Merge (PostgreSQL) | `ExecuteMerge` | `Mergeable` | `MergeResult` |
| Run any other SQL | `ExecuteSql` | `Sqlable` | The number of changed rows |

Statements that change the schema have pairs too, such as `ExecuteCreateTable` and `TableCreatable`. They cover tables, indexes, views, materialized views, schemas and types.

You can start from either side. These do the same:

```rust
use unidatabase::{ExecuteSearch, Searchable, Sqlite};
use uniquery::Select;

async fn both_ways<D>(db: &mut D) -> Result<(), D::Error>
where
    D: ExecuteSearch<Target = Sqlite>,
{
    // The query runs itself on the database.
    let _: Vec<(String,)> = Select::from("users").select("name").execute(db).await?;

    // The database runs SQL.
    let _: Vec<(String,)> = db.execute_search("SELECT name FROM users").await?;

    Ok(())
}
```

Use the first for queries from a builder, and the second for SQL written by hand.

<Callout type="warning" title="Names are not a security check">
Nothing stops you from passing a `DELETE` to `execute_search`. The traits show what code is meant to do. They don't protect you from SQL that you don't trust.
</Callout>

## What isn't translated

Unidatabase hides the **driver**, not the **database**. SQL that you write by hand is sent as it is, and has to suit the database that receives it. [Portable code](../guides/portable-code.md) explains how to support several.
