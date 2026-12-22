# Unidatabase

**A backend-independent database capability and execution layer for Rust.**

Unidatabase provides a common interface for building database-agnostic libraries and applications. It allows database operations to be expressed independently of the underlying driver or ORM, while leaving backend-specific execution to the selected adapter.

Built on [Uniquery](https://docs.rs/uniquery/latest/uniquery/), it uses Uniquery's query builders, operation nodes, and SQL compilation, and adds database capabilities, connection acquisition, transaction management, and common value and row types.

The separation is simple:

- **Uniquery** handles query construction and SQL compilation.
- **Unidatabase** defines database capabilities and execution interfaces.
- **Adapters** connect those interfaces to concrete database libraries.

This allows reusable libraries to depend on common abstractions while applications choose their database backend.

## Contents

- [Why Unidatabase?](#why-unidatabase)
- [Features](#features)
- [Design](#design)
- [Installation](#installation)
- [Quick start](#quick-start)
- [Building database-agnostic libraries](#building-database-agnostic-libraries)
- [Backend support](#backend-support)
- [Performance](#performance)
- [Examples](#examples)

## Why Unidatabase?

Libraries that interact with databases often depend directly on a particular driver or ORM. This couples their public APIs and implementation to that choice, making them harder to reuse across different database ecosystems.

Unidatabase provides an alternative: instead of requiring a single database executor, it exposes independent capabilities. A component declares only the operations it needs, and any compatible backend can provide them.

For example, a repository might require searching, inserting, and deleting, without needing to know whether the application uses SQLx or Diesel.

Unidatabase does not replace database libraries. It provides a shared abstraction over them.

## Features

- **Independent capabilities:** require only the database operations a component uses.
- **Query integration:** use Uniquery's builders and operation nodes.
- **Connection management:** acquire connections through `Poolable`.
- **Transactions:** manage transaction lifecycles through `Transactionable`.
- **Common data types:** work with database values and returned rows.
- **Extensible adapters:** integrate different database libraries and database engines.
- **Generic library design:** build repositories and services without depending on a specific backend.

## Design

Unidatabase separates database operations from execution contexts.

### Capabilities

Each database operation is represented by an independent trait.

| Capability | Responsibility |
|---|---|
| `Searchable` | Execute search operations and return rows |
| `Insertable` | Execute insert operations |
| `Updatable` | Execute update operations |
| `Deletable` | Execute delete operations |
| `Mergeable` | Execute merge operations |
| `RawExecutable` | Execute raw SQL statements |

Schema operations are also represented through independent capabilities.

There is no mandatory `Executor` trait. A backend implements the operations it supports, and consumers specify only the capabilities they require.

This keeps the abstraction flexible across different database libraries and execution models.

### Execution contexts

Two independent traits cover connection and transaction management:

- `Poolable` provides connection acquisition.
- `Transactionable` provides transaction lifecycle management.

The acquired connection and transaction context expose their own supported operation capabilities. They are not required to implement the same capabilities as the pool.

## Installation

Enable the adapter features required by your application.

**SQLx**

```toml
[dependencies]
unidatabase = { version = "0.1", features = ["sqlx-sqlite"] }
uniquery = "0.1"
tokio = { version = "1", features = ["full"] }
```

**Diesel Async**

```toml
[dependencies]
unidatabase = { version = "0.1", features = ["diesel-sqlite"] }
uniquery = "0.1"
tokio = { version = "1", features = ["full"] }
```

Replace the versions with the appropriate published releases.

The backend integrations are optional. Libraries that depend only on Unidatabase's traits and data types do not need to enable a specific adapter.

## Quick start

Unidatabase does not create or configure databases. Build a pool or connection with your database library as you normally would, then use it through Unidatabase's capabilities.

This example creates an in-memory SQLite pool with SQLx, inserts a record, and retrieves it.

```rust
use unidatabase::{
    DatabaseValue,
    adapters::sqlx::{SqlxSqliteError, SqlxSqlitePool},
    capabilities::{Insertable, RawExecutable, Searchable},
};
use sqlx::sqlite::SqlitePoolOptions;
use uniquery::{
    builder::{InsertQueryBuilder, SelectQueryBuilder},
    node::{expression::Operator, reference::col, value::val},
};

#[tokio::main]
async fn main() -> Result<(), SqlxSqliteError> {
    let mut db: SqlxSqlitePool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;

    db.execute_raw(
        "CREATE TABLE users (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            age INTEGER NOT NULL
        )",
    )
    .await?;

    let insert = InsertQueryBuilder::into("users")
        .columns(["name", "age"])
        .values_row([val("Ada"), val(37_i64)])
        .into_operation_node();

    db.insert(insert).await?;

    let select = SelectQueryBuilder::new()
        .select_many(["id", "name", "age"])
        .from("users")
        .where_compare(col("id"), Operator::Eq, val(1_i64))
        .into_operation_node();

    let rows = db.search(select).await?;

    assert_eq!(
        rows[0].get("name"),
        Some(&DatabaseValue::String("Ada".into()))
    );

    println!("Found user: {:?}", rows[0]);

    Ok(())
}
```

Query construction comes from Uniquery; execution comes from Unidatabase's capabilities.

## Building database-agnostic libraries

Unidatabase is designed to let libraries express their database requirements through generic bounds rather than concrete backend types.

For example, a function that only searches does not need to know about insertion, deletion, or connection pooling:

```rust
use unidatabase::capabilities::Searchable;
use uniquery::{
    builder::SelectQueryBuilder,
    node::{expression::Operator, reference::col, value::val},
};

async fn find_user<DB>(
    db: &mut DB,
    id: i64,
) -> Result<Option<DB::Row>, DB::Error>
where
    DB: Searchable,
{
    let query = SelectQueryBuilder::new()
        .select_many(["id", "name", "age"])
        .from("users")
        .where_compare(col("id"), Operator::Eq, val(id))
        .into_operation_node();

    let mut rows = db.search(query).await?;

    Ok(rows.pop())
}
```

A component that needs more operations can declare additional bounds:

```rust
use unidatabase::capabilities::{
    Deletable,
    Insertable,
    Searchable,
};

async fn manage_users<DB>(db: &mut DB)
where
    DB: Insertable + Searchable + Deletable,
{
    // Backend-independent database operations.
}
```

The application supplies a compatible implementation, while the library remains independent of the selected database driver or ORM.

## Backend support

Every adapter execution context implements `Backend`, which exposes two
runtime identifiers independently of its operation capabilities:

```rust
use unidatabase::{Adapter, Backend, Dialect};

fn inspect<DB: Backend>() {
    match DB::ADAPTER {
        Adapter::Sqlx => println!("Using SQLx"),
        Adapter::Diesel => println!("Using Diesel"),
        Adapter::Other => println!("Using another adapter"),
    }

    match DB::DIALECT {
        Dialect::Sqlite => println!("SQLite"),
        Dialect::Postgres => println!("PostgreSQL"),
        Dialect::MySql => println!("MySQL"),
        Dialect::Other => println!("Another SQL dialect"),
    }
}
```

`Adapter` and `Dialect` are enums, so consumers can match on backend identity
without relying on string comparisons. Both include an `Other` variant for
custom integrations.

Backend integrations are enabled through Cargo features. Each adapter provides implementations for the supported database engines and execution contexts.

| Database library | Database | Feature |
|---|---|---|
| SQLx | SQLite | `sqlx-sqlite` |
| SQLx | PostgreSQL | `sqlx-postgres` |
| SQLx | MySQL | `sqlx-mysql` |
| Diesel Async | SQLite | `diesel-sqlite` |
| Diesel Async | PostgreSQL | `diesel-postgres` |
| Diesel Async | MySQL | `diesel-mysql` |

Each backend is enabled independently. The PostgreSQL adapters expose `Mergeable` on PostgreSQL 15 and later. PostgreSQL and MySQL integration tests use `SQLX_POSTGRES_URL`, `SQLX_MYSQL_URL`, `DIESEL_POSTGRES_URL`, and `DIESEL_MYSQL_URL`; in CI, configure the variables for the backends being tested.

## Performance

The following benchmarks compare native SQLx and Diesel operations against equivalent operations performed through Unidatabase across SQLite, PostgreSQL, and MySQL.

All values represent the central estimates reported by Criterion. Additional latency is calculated as `Unidatabase - Native`, and relative overhead is calculated against native execution. Negative overhead means Unidatabase was faster in that measurement.

### Query compilation

Measures the time required to compile a Uniquery `SelectQueryNode` into SQL, independently of database execution.

| Operation | Compilation time |
|---|---:|
| SQLite SELECT compilation | 6.27 µs |

### Raw execution

Measures raw SQL execution through each driver, comparing native execution against Unidatabase's adapter.

| Database | Driver | Native | Unidatabase | Additional latency | Relative overhead |
|---|---|---:|---:|---:|---:|
| SQLite | SQLx | 173.92 µs | 178.44 µs | +4.52 µs | +2.6% |
| SQLite | Diesel | 120.63 µs | 123.29 µs | +2.66 µs | +2.2% |

### Insert operations

Measures equivalent INSERT operations using native driver queries and Unidatabase's query builder and adapter. Insert timings include query compilation and execution.

| Database | Driver | Native | Unidatabase | Additional latency | Relative overhead |
|---|---|---:|---:|---:|---:|
| SQLite | SQLx | 178.39 µs | 223.57 µs | +45.18 µs | +25.3% |
| SQLite | Diesel | 121.74 µs | 140.99 µs | +19.25 µs | +15.8% |
| PostgreSQL | SQLx | 3.709 ms | 3.657 ms | -0.053 ms | -1.4% |
| PostgreSQL | Diesel | 4.288 ms | 4.414 ms | +0.126 ms | +2.9% |
| MySQL | SQLx | 7.130 ms | 7.150 ms | +0.020 ms | +0.3% |
| MySQL | Diesel | 103.10 ms | 102.66 ms | -0.44 ms | -0.4% |

PostgreSQL and MySQL currently return no insert ID through Unidatabase, so their native benchmarks also omit insert ID retrieval, except for MySQL Diesel, where both native and Unidatabase paths execute the additional `SELECT LAST_INSERT_ID()` query.

### Search operations

Measures SELECT execution, including fetching and decoding the resulting rows.

| Database | Driver | Native | Unidatabase | Additional latency | Relative overhead |
|---|---|---:|---:|---:|---:|
| SQLite | SQLx | 165.57 µs | 194.66 µs | +29.09 µs | +17.6% |
| SQLite | Diesel | 128.36 µs | 154.58 µs | +26.22 µs | +20.4% |

### Benchmark environment

Benchmarks were run using SQLite, PostgreSQL, and MySQL with their respective SQLx and Diesel adapters.

SQLite benchmarks use in-memory databases, while PostgreSQL and MySQL run in local Docker containers.

Benchmark results are specific to the hardware, software, database configuration, and runtime environment used during testing. System load and background processes can also influence measurements, so results should be treated as indicative rather than universal performance guarantees.

## License

Unidatabase is distributed under the MIT license.
