# unidatabase

Backend execution capabilities for [Uniquery](https://docs.rs/uniquery/latest/uniquery/).

Uniquery owns query builders, operation nodes, and SQL compilation. Unidatabase owns
connection pools, execution capabilities, transactions, dynamic rows, values, and
backend-specific conversion.

## Adapter layout and implementation status

Each adapter is organized by backend. Every backend has its own `mod.rs`, `query.rs`,
and `schema.rs`, with room for backend-specific support files.

```text
src/adapters/
├── diesel/
│   ├── mod.rs
│   ├── sqlite/{mod.rs,query.rs,schema.rs}
│   ├── postgres/{mod.rs,query.rs,schema.rs}
│   └── mysql/{mod.rs,query.rs,schema.rs}
└── sqlx/
    ├── mod.rs
    ├── sqlite/{mod.rs,query.rs,schema.rs}
    ├── postgres/{mod.rs,query.rs,schema.rs}
    └── mysql/{mod.rs,query.rs,schema.rs}
```

| Adapter | Backend | Status | Tests |
|---|---|---|---|
| SQLx | SQLite | Initial implementation | In-memory integration tests |
| Diesel Async | SQLite | Initial implementation | In-memory integration tests |
| SQLx | PostgreSQL / MySQL | Backend module skeletons; implementation pending | None |
| Diesel Async | PostgreSQL / MySQL | Backend module skeletons; implementation pending | None |

The Diesel SQLite adapter uses `SyncConnectionWrapper<SqliteConnection>`. This is
Diesel Async's async bridge for SQLite; it runs synchronous SQLite work on a blocking
thread. The initial pool deliberately serializes access to one connection so an
in-memory database is shared by all operations.

## Features

```toml
[dependencies]
unidatabase = { version = "0.1", features = ["sqlx-sqlite", "diesel-sqlite"] }
```

Run the SQLite adapter tests:

```sh
cargo test --features test-sqlite
```

Or test the adapters independently:

```sh
cargo test --features sqlx-sqlite --test sqlx_sqlite
cargo test --features diesel-sqlite --test diesel_sqlite
```

## Basic usage

```rust,ignore
use uniquery::builder::{InsertQueryBuilder, SelectQueryBuilder};
use unidatabase::{
    adapters::sqlx::SqlxSqlitePool,
    capabilities::{Insertable, Searchable},
    Transactional,
};

let mut db = SqlxSqlitePool::in_memory().await?;
db.execute_raw("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL)").await?;

db.transaction(async |tx| {
    tx.insert(
        InsertQueryBuilder::into("users")
            .columns(["name"])
            .values_row(["Ada"])
            .into_operation_node(),
    ).await?;
    Ok(())
}).await?;

let rows = db.search(
    SelectQueryBuilder::new()
        .select_all()
        .from("users")
        .into_operation_node(),
).await?;
```

## Design notes

- Capability traits are independent. There is no mandatory CRUD or schema-manager trait.
- Concrete pools, acquired connections, and transaction executors implement the
  capabilities they support directly.
- `Pool` exposes connection acquisition; pool capability implementations acquire a
  connection internally for each operation.
- `Executor` is a marker that supplies a common error type; it does not aggregate capabilities.
- `Transactional` exposes the same async-callback transaction model for both adapters.
  A callback returning `Ok(value)` commits and returns `value`; a callback returning
  `Err(error)` rolls back and returns the error. The callback receives an executor that
  implements the same query/schema capabilities as the corresponding connection.
- Dynamic rows own their column metadata and values and do not require Rust model types.
  SQLite adapters currently decode native storage classes (NULL, integer, float, text,
  and blob). Rich semantic types such as dates, UUIDs, JSON, and decimals need explicit
  schema-aware conversion before they can be decoded losslessly.
- Uniquery's `SqlValue` is the input parameter boundary. Unsupported arrays and integer
  values outside SQLite's signed 64-bit range return explicit errors. Adapter-side values
  are bound separately; `ValueNode.immediate = true` is rejected before compilation.
- DML `RETURNING` is currently rejected explicitly rather than silently discarded.


## SQLite examples

The runnable examples demonstrate Uniquery-based inserts and dynamic selects,
plus transaction commit and rollback behavior.

```bash
cargo run --example sqlx_sqlite --features sqlx-sqlite
cargo run --example diesel_sqlite --features diesel-sqlite
```

Both examples use an in-memory SQLite database and create their tables with
raw DDL for setup.
