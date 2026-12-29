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
| `strict` | Fails on Uniquery clauses that the database does not have, instead of sending them. Meant for tests |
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

The `_returning` methods need a database that has the clause (`SupportsReturning`), so they do not compile for MySQL. Other clauses inside a statement are not checked, unless you enable the `strict` feature, for example in your tests. MariaDB uses the MySQL adapters and has `RETURNING` on some statements: run those with `execute_sql_returning`, which is always available.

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

`execute_one` and `execute_optional` return a single row instead of a `Vec`. `exactly_one` and `at_most_one` do the same for the rows of a `RETURNING` clause.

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

These results come from the benchmarks run on GitHub Actions. Each cell shows the median as `native → Unidatabase`, with the difference relative to native. A negative difference means Unidatabase measured faster. Shared CI runners are noisy, so read small differences as indicative only.

The clearest costs are in some large fetches, such as 10,000 narrow rows on PostgreSQL. Some large wide-row fetches, with SQLx on SQLite and Diesel on MySQL, favour Unidatabase by a wide margin; the benchmarks alone don't show why.

### SQLx

| Operation | SQLite | PostgreSQL | MySQL |
|---|---:|---:|---:|
| Fetch 1 narrow row | 26.2 µs → 28 µs (+7%) | 100 µs → 105 µs (+5%) | 145 µs → 146 µs (+0%) |
| Fetch 100 narrow rows | 177 µs → 185 µs (+5%) | 166 µs → 188 µs (+13%) | 219 µs → 232 µs (+6%) |
| Fetch 10,000 narrow rows | 15 ms → 14.2 ms (-5%) | 5.32 ms → 7.14 ms (+34%) | 6.32 ms → 7.63 ms (+21%) |
| Fetch 1 wide row | 32 µs → 35.6 µs (+11%) | 108 µs → 111 µs (+3%) | 126 µs → 128 µs (+2%) |
| Fetch 100 wide rows | 918 µs → 752 µs (-18%) | 420 µs → 465 µs (+11%) | 377 µs → 415 µs (+10%) |
| Fetch 10,000 wide rows | 126 ms → 85.7 ms (-32%) | 29.6 ms → 33.8 ms (+14%) | 21.2 ms → 24.5 ms (+15%) |
| Lookup, 1 parameter | 28 µs → 28.1 µs (+0%) | 104 µs → 106 µs (+2%) | 116 µs → 116 µs (-0%) |
| Lookup, 50 parameters | 34.2 µs → 34.5 µs (+1%) | 114 µs → 114 µs (-0%) | 135 µs → 139 µs (+3%) |
| Insert, 5 parameters | 29.8 µs → 28 µs (-6%) | 108 µs → 108 µs (+0%) | 117 µs → 117 µs (-0%) |
| Insert, 50 parameters | 31 µs → 31.3 µs (+1%) | 114 µs → 116 µs (+2%) | 130 µs → 130 µs (+0%) |
| Transaction, 10 inserts | 324 µs → 325 µs (+1%) | 1.23 ms → 1.25 ms (+2%) | 1.37 ms → 1.43 ms (+4%) |
| Pool acquire and query | 119 µs → 115 µs (-3%) | 309 µs → 311 µs (+1%) | 337 µs → 339 µs (+1%) |

### Diesel Async

| Operation | SQLite | PostgreSQL | MySQL |
|---|---:|---:|---:|
| Fetch 1 narrow row | 20.2 µs → 20.8 µs (+3%) | 262 µs → 269 µs (+3%) | 239 µs → 239 µs (-0%) |
| Fetch 100 narrow rows | 70.5 µs → 83.4 µs (+18%) | 308 µs → 341 µs (+10%) | 315 µs → 336 µs (+6%) |
| Fetch 10,000 narrow rows | 5.51 ms → 6.66 ms (+21%) | 3.31 ms → 4.73 ms (+43%) | 6.28 ms → 6.78 ms (+8%) |
| Fetch 1 wide row | 30.1 µs → 31.7 µs (+5%) | 278 µs → 283 µs (+2%) | 229 µs → 234 µs (+2%) |
| Fetch 100 wide rows | 389 µs → 393 µs (+1%) | 514 µs → 502 µs (-2%) | 682 µs → 522 µs (-24%) |
| Fetch 10,000 wide rows | 52.4 ms → 51.7 ms (-1%) | 19.7 ms → 18.8 ms (-5%) | 37.2 ms → 24.3 ms (-35%) |
| Lookup, 1 parameter | 19.6 µs → 20.4 µs (+4%) | 270 µs → 267 µs (-1%) | 203 µs → 208 µs (+3%) |
| Lookup, 50 parameters | 33.8 µs → 36.1 µs (+7%) | 319 µs → 324 µs (+1%) | 266 µs → 269 µs (+1%) |
| Insert, 5 parameters | 22.2 µs → 22.7 µs (+2%) | 273 µs → 272 µs (-0%) | 206 µs → 216 µs (+5%) |
| Insert, 50 parameters | 32.9 µs → 33.4 µs (+1%) | 317 µs → 320 µs (+1%) | 259 µs → 272 µs (+5%) |
| Transaction, 10 inserts | 237 µs → 242 µs (+2%) | 2.8 ms → 2.77 ms (-1%) | 2.19 ms → 2.14 ms (-2%) |
| Pool acquire and query | 35.5 µs → 37.4 µs (+5%) | 339 µs → 342 µs (+1%) | 261 µs → 270 µs (+3%) |

### Query compilation

| Query | Uniquery alone | Through Unidatabase |
|---|---:|---:|
| Primary key select | 751 ns | 817 ns |
| Select with joins | 3.69 µs | 3.91 µs |
| Insert of 100 rows | 49.2 µs | 43.6 µs |

### Row decoding

Time to decode 10,000 rows, with no database involved:

| Rows | By hand | Into a tuple | By column name |
|---|---:|---:|---:|
| Narrow | 178 µs | 287 µs | 577 µs |
| Wide | 97.0 µs | - | 11.0 ms |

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
