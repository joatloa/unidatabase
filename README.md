# Unidatabase

**Backend-independent database execution for Rust.**

Unidatabase lets application and library code state what it does with a database (search, insert, create a table, run a transaction) without naming the driver that does it. Adapters for [SQLx](https://docs.rs/sqlx) and [Diesel Async](https://docs.rs/diesel-async) cover SQLite, PostgreSQL and MySQL.

You can run hand-written SQL with bound parameters, or queries built with [Uniquery](https://docs.rs/uniquery).

## Who is this for?

Unidatabase is meant for **library authors** who want their library to work with whichever database backend its users choose.

If you are writing an application, such as an API, you don't need it: use SQLx or Diesel directly and skip the extra layer. The exception is an application that uses a library built on Unidatabase, which enables the adapter for its backend.

## Contents

- [Who is this for?](#who-is-this-for)
- [Status](#status)
- [Installation](#installation)
- [Quick start](#quick-start)
- [Capabilities](#capabilities)
- [Writing database-agnostic code](#writing-database-agnostic-code)
- [Connections, transactions and migrations](#connections-transactions-and-migrations)
- [Values, rows and errors](#values-rows-and-errors)
- [Backend support](#backend-support)
- [Performance](#performance)
- [Development](#development)
- [License](#license)

## Status

Unidatabase is in active development, driven by the needs of the Authr library. **Any release, including a patch release, can contain breaking changes**, so pin an exact version.

A library and the application using it must resolve to the same Unidatabase version, or the trait bounds won't match. If your public API uses Unidatabase's traits, consider re-exporting the crate with `pub use unidatabase;`.

The minimum supported Rust version is 1.100.

## Installation

A library should not enable any adapter feature. It only needs the traits and types, and the application picks the backend.

```toml
[dependencies]
unidatabase = "=0.2.0"
uniquery = "0.3" # if you build queries with Uniquery
```

The default `uniquery-types` feature brings in Uniquery. If you only use hand-written SQL, set `default-features = false`.

Enable an adapter only where you need a real database, such as in your tests:

```toml
[dev-dependencies]
unidatabase = { version = "=0.2.0", features = ["sqlx-sqlite"] }
sqlx = { version = "0.8", features = ["runtime-tokio", "sqlite"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

An application using your library lists the adapter under `[dependencies]` instead.

| Feature | Enables |
|---|---|
| `sqlx-sqlite`, `sqlx-postgres`, `sqlx-mysql` | One SQLx adapter |
| `diesel-sqlite`, `diesel-postgres`, `diesel-mysql` | One Diesel Async adapter |
| `sqlx-all`, `diesel-all` | All three databases of one driver |
| `full` | All six adapters |
| `uniquery` | Uniquery builders and nodes as inputs |
| `uniquery-types` (default) | `uniquery`, plus its decimal, UUID, JSON and date and time values |
| `derive` | `#[derive(FromRow)]` |
| `chrono`, `uuid`, `json` | Decoding columns into `chrono`, `uuid` and `serde_json` types |

## Quick start

This shows Unidatabase running against a real database, as your tests or your library's users would. Unidatabase does not create or configure databases: build a pool or connection with your database library, then use it through Unidatabase's traits.

```rust
use sqlx::sqlite::SqlitePoolOptions;
use unidatabase::{adapter::sqlx::SqlxError, *};
use uniquery::{Insert, Select, col, val};

#[tokio::main]
async fn main() -> Result<(), SqlxError> {
    // One connection, so the in-memory database is shared by every statement.
    let mut db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;

    db.execute_sql("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL)")
        .await?;

    // A Uniquery builder compiles itself for the database that runs it.
    Insert::into("users")
        .columns(("id", "name"))
        .values((1, "Ada"))
        .execute(&mut db)
        .await?;

    let users: Vec<(i64, String)> = Select::from("users")
        .select(("id", "name"))
        .where_(col("id").eq(val(1)))
        .execute(&mut db)
        .await?;

    assert_eq!(users, [(1, "Ada".to_owned())]);

    // Hand-written SQL works too.
    let names: Vec<(String,)> = db
        .execute_search(("SELECT name FROM users WHERE id = ?", params![1_i64]))
        .await?;

    assert_eq!(names[0].0, "Ada");

    Ok(())
}
```

## Capabilities

Each operation is a pair of traits. An **executor** (connection, pool or transaction) implements the `Execute*` side. An **input** (such as a query builder) implements the matching side and compiles itself for the executor's database.

| Executor | Input | Result |
|---|---|---|
| `ExecuteSearch` | `Searchable` | Rows |
| `ExecuteInsert` | `Insertable` | `InsertResult`, or rows |
| `ExecuteUpdate` | `Updatable` | `UpdateResult`, or rows |
| `ExecuteDelete` | `Deletable` | `DeleteResult`, or rows |
| `ExecuteMerge` | `Mergeable` | `MergeResult`, or rows |
| `ExecuteSql` | `Sqlable` | Affected row count, or rows |

Schema statements have their own pairs, such as `ExecuteCreateTable` and `TableCreatable`, covering tables, indexes, views, materialized views, schemas and types.

To receive the rows of a `RETURNING` clause, use the `_returning` form, such as `execute_insert_returning`. The plain form discards them.

The `_returning` methods need a database that has the clause (`SupportsReturning`), so they do not compile for MySQL. Other clauses are checked when a Uniquery query is compiled, so `ON CONFLICT` on MySQL fails before it is sent. Hand-written SQL is not checked. MariaDB uses the MySQL adapters and has `RETURNING` on some statements: run those with `execute_sql_returning`, which is always available.

To get a generated id on MySQL, run `SELECT LAST_INSERT_ID()` on the same connection after the insert, for example inside a transaction.

An executor does not check that a statement matches the method it is passed to, so a trait bound states intent and is not a security boundary. Bind untrusted data as parameters and never build SQL text from it.

## Writing database-agnostic code

SQL is not portable between backends. Unidatabase doesn't translate hand-written SQL, so make sure your queries work on every backend you support, and test each one.

Name only the capabilities you need. This function works with SQLx or Diesel, on any SQL database:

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

Hand-written SQL is sent as written, so placeholders follow the database: `$1` for PostgreSQL, `?` for MySQL and either for SQLite. To stay portable with parameters, pass a Uniquery builder or implement an input trait such as `Searchable`.

Code that needs to know what it is running on can read `Backend::ADAPTER` and `Backend::DIALECT`.

A custom SQL backend implements `Context` and the two methods of `Driver` (`fetch` and `run`), and receives the statement capabilities its target supports.

## Connections, transactions and migrations

`Poolable::acquire` hands out a dedicated connection from a pool.

A reference to a pool is an executor too, so a shared pool needs no cloning: `query.execute(&mut &pool)`.

`Transactionable::transaction` commits when the callback returns `Ok` and rolls back when it returns `Err`. The error can be your own type, if it converts from the executor's. A transaction started inside the callback becomes a savepoint.

```rust
use unidatabase::{ExecuteSql, SqlTarget, Transactionable};

async fn seed<D>(db: &mut D) -> Result<u64, D::Error>
where
    D: Transactionable,
    D::Target: SqlTarget,
    D::Transaction: ExecuteSql,
{
    db.transaction(async |tx| {
        tx.execute_sql("INSERT INTO accounts (balance) VALUES (100)").await
    })
    .await
}
```

On SQLite, a transaction takes the write lock when it begins, so that concurrent transactions wait for each other instead of failing with `database is locked`. How long they wait is the connection's busy timeout, which is 5 seconds in SQLx and **zero in Diesel**: set `PRAGMA busy_timeout` there. For a transaction that only reads, use `transaction_with(TransactionOptions::new().read_only(), ...)`, which takes no write lock.

`Migrator` applies an ordered list of `Migration`s and can roll back the latest one that has a `down` script. Applied migrations are recorded in the `__unidatabase_migrations` table together with a checksum, and `Migrator::run` fails if the script of an applied migration has changed. Libraries should record theirs in a table of their own:

```rust
use unidatabase::{Migration, MigrationError, MigrationHistory, Migrator};

fn migrator() -> Result<Migrator, MigrationError> {
    let users = Migration::new("0001_users", "CREATE TABLE users (id INTEGER PRIMARY KEY)")
        .with_down("DROP TABLE users");

    Ok(Migrator::new(vec![users])?.with_history(MigrationHistory::new("my_library_migrations")?))
}
```

The SQLx and Diesel adapters hold a database lock while they apply or roll back migrations, so several processes can start at once and each migration still runs once. To adopt a schema that another tool created, record its migrations with `ExecuteMigration::mark_applied`.

## Values, rows and errors

Parameters and results use the `Value` enum, and `params!` builds a parameter list. Rows convert through `FromRow` into tuples of up to eight columns, `DynamicRow` or your own types. With the `derive` feature, `#[derive(FromRow)]` matches struct fields to columns by name, and supports `rename`, `default`, `skip`, `flatten` and `try_from`.

`execute_one` and `execute_optional` return a single row instead of a `Vec`. `execute_stream` returns the rows one by one, for results that are too large to hold in memory. Its executor stays busy until the stream ends or is dropped. `exactly_one` and `at_most_one` do the same for the rows of a `RETURNING` clause.

Adapter errors (`SqlxError`, `DieselError`) implement `DatabaseError`, which offers `kind()` and `constraint()` for handling failures without depending on a driver.

How values are bound and decoded differs between databases and adapters. Check the documentation of the adapter module you use.

## Backend support

| Database | SQLx | Diesel Async |
|---|---|---|
| SQLite | `sqlx-sqlite` | `diesel-sqlite` |
| PostgreSQL | `sqlx-postgres` | `diesel-postgres` |
| MySQL | `sqlx-mysql` | `diesel-mysql` |

SQLx executors are its pool, pooled connection, connection and transaction. Diesel executors are a connection, a `deadpool` pool and a pooled connection.

Some operations exist only where the database has them, which is checked at compile time:

| Operation | SQLite | PostgreSQL | MySQL |
|---|:---:|:---:|:---:|
| `RETURNING` | Yes | Yes | No |
| Schemas | No | Yes | Yes |
| `MERGE` | No | Yes | No |
| User-defined types | No | Yes | No |
| Materialized views | No | Yes | No |

`MERGE` needs PostgreSQL 15 or later, and `RETURNING` on it needs PostgreSQL 17.

MySQL commits schema changes implicitly, so neither a transaction nor a failed migration can undo them. Keep each MySQL migration to one schema change, so that a failure cannot leave it half applied.

## Performance

These results come from benchmarks run on GitHub Actions. Each cell shows the median as `native → Unidatabase`, with the difference relative to native. A negative difference means Unidatabase measured faster. Shared CI runners are noisy, so small differences should be treated as indicative only.

The clearest overhead appears in large narrow-row fetches, particularly with Diesel on PostgreSQL. Large wide-row fetches show a different pattern: Unidatabase is substantially faster in some cases, notably Diesel on MySQL and SQLx on SQLite. The benchmarks alone don't establish why these differences occur.

### SQLx

| Operation | SQLite | PostgreSQL | MySQL |
|---|---:|---:|---:|
| Fetch 1 narrow row | 21.8 µs → 24.0 µs (+10%) | 144 µs → 145 µs (+1%) | 215 µs → 216 µs (+0%) |
| Fetch 100 narrow rows | 121 µs → 142 µs (+17%) | 225 µs → 244 µs (+9%) | 292 µs → 316 µs (+8%) |
| Fetch 10,000 narrow rows | 9.97 ms → 10.6 ms (+7%) | 6.14 ms → 7.52 ms (+22%) | 5.94 ms → 7.34 ms (+23%) |
| Fetch 1 wide row | 25.8 µs → 28.0 µs (+9%) | 150 µs → 157 µs (+5%) | 183 µs → 194 µs (+6%) |
| Fetch 100 wide rows | 630 µs → 618 µs (-2%) | 504 µs → 543 µs (+8%) | 475 µs → 513 µs (+8%) |
| Fetch 10,000 wide rows | 104 ms → 71.7 ms (-31%) | 35.0 ms → 39.5 ms (+13%) | 23.2 ms → 28.3 ms (+22%) |
| Lookup, 1 parameter | 21.8 µs → 22.8 µs (+5%) | 147 µs → 148 µs (+1%) | 176 µs → 179 µs (+2%) |
| Lookup, 50 parameters | 29.7 µs → 30.4 µs (+2%) | 165 µs → 167 µs (+1%) | 208 µs → 211 µs (+2%) |
| Insert, 5 parameters | 24.6 µs → 24.5 µs (-1%) | 157 µs → 157 µs (0%) | 168 µs → 171 µs (+2%) |
| Insert, 50 parameters | 27.0 µs → 28.0 µs (+4%) | 162 µs → 161 µs (0%) | 183 µs → 183 µs (0%) |
| Transaction, 10 inserts | 265 µs → 314 µs (+18%) | 1.72 ms → 1.74 ms (+1%) | 1.94 ms → 1.97 ms (+2%) |
| Pool acquire and query | 94.8 µs → 94.9 µs (0%) | 402 µs → 408 µs (+1%) | 454 µs → 466 µs (+3%) |

### Diesel Async

| Operation | SQLite | PostgreSQL | MySQL |
|---|---:|---:|---:|
| Fetch 1 narrow row | 31.6 µs → 33.3 µs (+6%) | 280 µs → 283 µs (+1%) | 226 µs → 230 µs (+1%) |
| Fetch 100 narrow rows | 97.3 µs → 117 µs (+20%) | 317 µs → 347 µs (+10%) | 302 µs → 303 µs (0%) |
| Fetch 10,000 narrow rows | 6.29 ms → 7.85 ms (+25%) | 3.32 ms → 5.14 ms (+55%) | 6.03 ms → 6.84 ms (+13%) |
| Fetch 1 wide row | 42.7 µs → 43.1 µs (+1%) | 300 µs → 303 µs (+1%) | 220 µs → 220 µs (0%) |
| Fetch 100 wide rows | 501 µs → 507 µs (+1%) | 470 µs → 462 µs (-2%) | 643 µs → 498 µs (-23%) |
| Fetch 10,000 wide rows | 52.6 ms → 53.7 ms (+2%) | 18.1 ms → 18.4 ms (+2%) | 36.8 ms → 23.0 ms (-37%) |
| Lookup, 1 parameter | 31.6 µs → 32.5 µs (+3%) | 266 µs → 279 µs (+5%) | 199 µs → 204 µs (+2%) |
| Lookup, 50 parameters | 44.5 µs → 46.8 µs (+5%) | 328 µs → 338 µs (+3%) | 252 µs → 256 µs (+2%) |
| Insert, 5 parameters | 33.7 µs → 34.1 µs (+1%) | 300 µs → 307 µs (+2%) | 205 µs → 208 µs (+1%) |
| Insert, 50 parameters | 43.2 µs → 45.5 µs (+5%) | 344 µs → 354 µs (+3%) | 258 µs → 257 µs (0%) |
| Transaction, 10 inserts | 347 µs → 386 µs (+11%) | 3.23 ms → 3.16 ms (-2%) | 2.24 ms → 2.25 ms (0%) |
| Pool acquire and query | 61.3 µs → 62.9 µs (+3%) | 384 µs → 377 µs (-2%) | 285 µs → 289 µs (+2%) |

### Query compilation

| Query | Uniquery alone | Through Unidatabase |
|---|---:|---:|
| Primary key select | 560 ns | 705 ns |
| Select with joins | 2.81 µs | 3.04 µs |
| Insert of 100 rows | 21.4 µs | 27.3 µs |

### Row decoding

Time to decode 10,000 rows, with no database involved:

| Rows | By hand | Into a tuple | By column name |
|---|---:|---:|---:|
| Narrow | 186 µs | 300 µs | 514 µs |
| Wide | 71.9 µs | - | 8.22 ms |

Looking columns up by name is much slower than the by-hand baseline on wide rows. In hot paths, consider reading values by position.

## Development

SQLite tests need no server:

```sh
cargo test-sqlite
```

For PostgreSQL and MySQL, start the containers and set the server URLs:

```sh
docker compose up -d --wait

export SQLX_POSTGRES_URL=postgres://postgres:1234@127.0.0.1:15432/unidatabase_test
export DIESEL_POSTGRES_URL=$SQLX_POSTGRES_URL
export SQLX_MYSQL_URL=mysql://root:1234@127.0.0.1:13306/unidatabase_test
export DIESEL_MYSQL_URL=$SQLX_MYSQL_URL

cargo test-all
```

Without these variables, server tests are skipped locally and fail in CI.

### Benchmarks

```sh
cargo bench --all-features --bench uniquery  # compilation and row decoding
cargo bench --all-features --bench sqlx      # adapter against native SQLx
cargo bench --all-features --bench diesel    # adapter against native Diesel
```

## License

Unidatabase is distributed under the [MIT license](LICENSE).
