# unidatabase

Backend-neutral database capabilities for [Uniquery](https://docs.rs/uniquery/latest/uniquery/).

Uniquery owns query builders, operation nodes, and SQL compilation. Unidatabase
provides independent operation capabilities, pool acquisition, transaction
lifecycle, dynamic rows and values, and backend integrations.

## Design

Unidatabase has no mandatory `Executor` trait. A backend operation capability
already has access to the backend type on which it is implemented, so a common
executor supertrait would add no useful abstraction.

Operation capabilities are independent:

- `Searchable`, `Insertable`, `Updatable`, `Deletable`, and `Mergeable`
- Independent schema capabilities such as `TableCreatable` and `IndexDroppable`
- `RawExecutable` for arbitrary SQL strings; non-SQL backends do not implement it

Execution-context traits are also independent:

- `Poolable` only acquires a connection. It does not require the acquired
  connection to implement any particular operation capability.
- `Transactionable` manages commit/rollback and exposes a transaction context
  that implements its own supported operation capabilities.

The SQLite adapters implement capabilities directly on the backend pool,
pooled-connection, and transaction types. The exported `SqlxSqlitePool`,
`DieselSqlitePool`, and connection names are type aliases, not Unidatabase
newtype wrappers.

## SQLite adapters

| Adapter | Backend | Status | Tests |
|---|---|---|---|
| SQLx | SQLite | Initial implementation | In-memory integration tests |
| Diesel Async | SQLite | Initial implementation | In-memory integration tests |
| SQLx | PostgreSQL / MySQL | Not implemented yet (feature flag only) | None |
| Diesel Async | PostgreSQL / MySQL | Not implemented yet (feature flag only) | None |

## Usage

### SQLx

```rust,ignore
use unidatabase::{
    Poolable, Transactionable,
    adapters::sqlx::{SqlxSqliteError, in_memory_sqlite_pool},
    capabilities::{Insertable, RawExecutable, Searchable},
};

let mut db = in_memory_sqlite_pool().await?;
db.execute_raw("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL)").await?;

let mut connection = db.acquire().await?;
connection.search(select_node).await?;

// A transaction callback uses the same operation capabilities.
db.transaction(async |tx| {
    tx.insert(insert_node).await?;
    tx.search(select_node).await?;
    Ok::<_, SqlxSqliteError>(())
}).await?;
```

### Diesel Async

```rust,ignore
use unidatabase::{
    Poolable, Transactionable,
    adapters::diesel::{DieselSqliteError, in_memory_sqlite_pool},
    capabilities::{Insertable, RawExecutable, Searchable},
};

let mut db = in_memory_sqlite_pool().await?;
db.execute_raw("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL)").await?;

let mut connection = db.acquire().await?;
connection.search(select_node).await?;

db.transaction(async |tx| {
    tx.insert(insert_node).await?;
    tx.search(select_node).await?;
    Ok::<_, DieselSqliteError>(())
}).await?;
```

The examples in `examples/` contain complete runnable workflows.

## Dynamic dispatch and transactions

The operation capability traits use `#[async_trait]` and are designed for trait
objects when their associated types are specified. Rust does not allow an
arbitrary `dyn TraitA + TraitB` combination of non-auto traits, so a consuming
library defines its own aggregate trait containing only the capabilities it
needs.

`Poolable` is object-safe when its `Connection` and `Error` associated types
are specified. Since it returns a concrete associated connection type, a trait
object must specify that type too. This keeps `Poolable` independent of
operation capabilities, but it means a cross-backend trait object cannot expose
`acquire()` without choosing a fixed connection type or introducing a
consumer-defined erased connection interface. Pool-level operation capabilities
can still be dynamically dispatched across backends.

`Transactionable` can be stored as a trait-object capability when its
associated types are specified, but its generic callback method is restricted
to concrete implementors (`Self: Sized`). Rust cannot dynamically dispatch an
arbitrary async callback while also allowing each consuming library to choose
a different combination of transaction operation capabilities. Supporting
transactions through a trait object therefore requires a separately designed
erased transaction interface with a fixed capability surface; this crate does
not pretend that `#[async_trait]` alone solves that constraint.

## Examples

```bash
cargo run --example sqlx_sqlite --features sqlx-sqlite
cargo run --example diesel_sqlite --features diesel-sqlite
```
