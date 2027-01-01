---
title: Reading rows
description: Turn rows into tuples or structs, and read one, many or a stream of them.
icon: table
---

You choose what a row becomes by naming the type of the result.

## Tuples

Quick, and enough for a few columns. Values are matched **by position**, and there can be up to eight:

```rust
use unidatabase::{ExecuteSearch, SqlTarget};

async fn users<D>(db: &mut D) -> Result<Vec<(i64, Option<String>)>, D::Error>
where
    D: ExecuteSearch,
    D::Target: SqlTarget,
{
    db.execute_search("SELECT id, nickname FROM users").await
}
```

Use an `Option` for a column that can be `NULL`. One column is a tuple too: `(String,)`, with the comma.

## Structs

With the feature `derive`, fields are matched to columns **by name**:

```rust
use unidatabase::{ExecuteSearch, FromRow, SqlTarget};

#[derive(FromRow)]
struct User {
    id: i64,
    #[unidatabase(rename = "display_name")]
    name: String,
    nickname: Option<String>,
}

async fn users<D>(db: &mut D) -> Result<Vec<User>, D::Error>
where
    D: ExecuteSearch,
    D::Target: SqlTarget,
{
    db.execute_search("SELECT id, display_name, nickname FROM users").await
}
```

| Attribute | Effect |
|---|---|
| `rename = "..."` | Reads a column with another name |
| `default` | Uses `Default` if there is no such column |
| `skip` | Never reads the field, and always uses `Default` |
| `flatten` | Fills a nested struct from the same row |
| `try_from = "T"` | Reads a `T`, then converts it with `TryFrom` |

Without the macro, implement `FromRow` yourself:

```rust
use unidatabase::{DecodeError, DynamicRow, FromRow};

struct User {
    id: i64,
    name: String,
}

impl FromRow for User {
    fn from_row(mut row: DynamicRow) -> Result<Self, DecodeError> {
        Ok(Self {
            id: row.try_take("id")?,
            name: row.try_take("name")?,
        })
    }
}
```

`try_take` moves a value out of the row, so read each column once. `try_get` copies it instead.

## Rows of unknown shape

Ask for `DynamicRow` if you only learn the columns while the program runs. It has the names in `columns()` and the values in `values()`.

## How many rows?

| You expect | From a query | From the database | If it isn't so |
|---|---|---|---|
| Any number | `execute` | `execute_search` | - |
| Exactly one | `execute_one` | `execute_search_one` | An error |
| One or none | `execute_optional` | `execute_search_optional` | An error if there are more |
| Too many for memory | `execute_stream` | `execute_search_stream` | - |

For the rows of a `RETURNING` clause, pass them to the functions `exactly_one` and `at_most_one`.

## One row at a time

A stream gives you rows as they arrive, so that a large result never has to fit in memory:

```rust
use std::pin::pin;

use futures_util::TryStreamExt;
use unidatabase::{ExecuteSearch, SqlTarget};

async fn print_names<D>(db: &mut D) -> Result<(), D::Error>
where
    D: ExecuteSearch,
    D::Target: SqlTarget,
{
    let mut names = pin!(db.execute_search_stream::<(String,)>("SELECT name FROM users"));
    while let Some((name,)) = names.try_next().await? {
        println!("{name}");
    }
    Ok(())
}
```

The connection is busy until the stream ends or is dropped. Diesel's SQLite adapter still loads all rows first.

## Which Rust types work

| Rust type | Needs the feature |
|---|---|
| `bool`, `i8` to `i128`, `u8` to `u64`, `f32`, `f64` | - |
| `String`, `Vec<u8>` | - |
| `Option<T>` of any of these | - |
| `NaiveDate`, `NaiveTime`, `NaiveDateTime`, `DateTime<Utc>` | `chrono` |
| `Uuid` | `uuid` |
| `serde_json::Value` | `json` |

The default feature `uniquery-types` includes the last three. A number that doesn't fit into your type is an error, and is never cut off. [Values](../reference/values.md) has the details for each database.
