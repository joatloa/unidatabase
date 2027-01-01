---
title: Handling errors
description: Find out what went wrong, without depending on a driver.
icon: circle-alert
---

Every adapter has its own error type, such as `SqlxError`. They all implement `DatabaseError`, so your code can ask the same two questions of each.

## Was a rule of the table broken?

`constraint` tells you which kind:

```rust
use unidatabase::{ConstraintKind, DatabaseError, ExecuteInsert, Sqlite, params};

/// Returns `false` if the name is taken.
async fn add_user<D>(db: &mut D, name: &str) -> Result<bool, D::Error>
where
    D: ExecuteInsert<Target = Sqlite>,
{
    let sql = "INSERT INTO users (name) VALUES (?)";
    match db.execute_insert((sql, params![name])).await {
        Ok(_) => Ok(true),
        Err(error) if error.constraint() == Some(ConstraintKind::Unique) => Ok(false),
        Err(error) => Err(error),
    }
}
```

| `ConstraintKind` | Meaning |
|---|---|
| `Unique` | The value is taken, or the primary key exists |
| `ForeignKey` | It refers to a row that doesn't exist, or that row is still needed |
| `NotNull` | A required value is missing |
| `Check` | A `CHECK` rule said no |

<Callout type="success">
Insert and handle the error, as above, instead of looking first. Two requests can look at the same moment, and both find the name free.
</Callout>

## What kind of failure was it?

| `kind()` | Meaning |
|---|---|
| `Connection` | The database can't be reached, or the pool is exhausted |
| `Compile` | The query can't be written for this database |
| `Bind` | A value can't be sent |
| `Execute` | The database rejected the statement |
| `Decode` | A result doesn't fit your Rust type |
| `Unsupported` | The database can't do this |
| `Migration` | A migration is invalid, was changed, or could not run |

More kinds can be added, so keep a `_` arm when you match on it.

<Callout type="warning">
With `Decode`, the statement has **already run**. If that matters for a change with `RETURNING`, run it in a [transaction](./transactions.md), which the error then undoes.
</Callout>
