---
title: Unidatabase
label: Introduction
template: landing
---

Unidatabase lets Rust code say **what** it does with a database, such as searching, inserting or running a transaction, without saying **which driver** does it.

<Diagram title="Your library talks to Unidatabase, and the adapter to the database">

```mermaid
flowchart LR
  library["<b>Your library</b><br/>says what it needs"]:::yours --> uni["<b>Unidatabase</b><br/>traits, rows, errors"]
  uni --> sqlx["SQLx adapter"] & diesel["Diesel Async<br/>adapter"]
  sqlx & diesel --> db[("SQLite<br/>PostgreSQL<br/>MySQL")]
```

</Diagram>

## Is it for you?

| You are writing | Use Unidatabase? |
|---|---|
| A library that stores data, for users with different databases | **Yes.** This is what it is made for |
| An application that uses such a library | Yes, to switch on the adapter for your database |
| An application with its own queries | No. Use SQLx or Diesel directly, and skip the extra layer |

## A taste

This function works with SQLx and with Diesel, on any of the three databases:

```rust
use unidatabase::{ExecuteSearch, SqlTarget};

async fn all_users<D>(db: &mut D) -> Result<Vec<(i64, String)>, D::Error>
where
    D: ExecuteSearch,
    D::Target: SqlTarget,
{
    db.execute_search("SELECT id, name FROM users").await
}
```

## What you get

<Cards>
  <Card title="Any driver" icon="plug" href="./getting-started/how-it-works.md">Six adapters: SQLx and Diesel Async, each for SQLite, PostgreSQL and MySQL.</Card>
  <Card title="Rows as your types" icon="table" href="./guides/reading-rows.md">Read rows into tuples or structs, all at once or one by one.</Card>
  <Card title="Transactions" icon="shield-check" href="./guides/transactions.md">Return an error, and everything is undone.</Card>
  <Card title="Migrations" icon="layers" href="./guides/migrations.md">Set up your library's tables safely, even if several servers start at once.</Card>
  <Card title="Errors you can handle" icon="circle-alert" href="./guides/errors.md">Find out that a name is taken without knowing the driver.</Card>
  <Card title="Mistakes caught early" icon="circle-check" href="./reference/databases.md">What a database cannot do often does not even compile.</Card>
</Cards>

<Callout type="warning" title="Early version">
Any release, including a patch release, can contain breaking changes. Pin an exact version, such as `=0.2.0`.
</Callout>
