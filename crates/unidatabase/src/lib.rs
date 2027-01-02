//! Backend-independent database execution for Rust.
//!
//! Unidatabase lets application code state what it does with a database
//! (search, insert, create a table, run a transaction) without naming the
//! driver that does it. It runs hand-written SQL with bound parameters and,
//! through the `uniquery` feature, queries built with Uniquery.
//!
//! # Modules
//!
//! * [`interface`] holds the traits, values, rows, errors and migrations. All
//!   of it is also re-exported at the crate root.
//! * [`adapter`] implements the interface for SQLx and Diesel Async.
//! * [`builder`] connects query-building libraries, currently Uniquery, to the
//!   interface.
//!
//! # Capabilities
//!
//! Each operation is a pair of traits. An *executor* implements the `Execute*`
//! side, such as [`ExecuteSearch`]. An *input*, such as a query builder,
//! implements the matching `-able` side, such as [`Searchable`], and compiles
//! itself for the executor's [`Target`].
//!
//! * Queries: search, insert, update, delete and merge.
//! * Arbitrary SQL: [`ExecuteSql`].
//! * Schema statements: tables, indexes, views, materialized views, schemas
//!   and types.
//!
//! Operations that a database lacks are ruled out at compile time. `MERGE`,
//! user-defined types and materialized views are PostgreSQL only; `CREATE
//! SCHEMA` and `DROP SCHEMA` need PostgreSQL or MySQL.
//!
//! Beyond statements, there are [`Poolable`] for handing out connections,
//! [`Transactionable`] for atomic work and [`ExecuteMigration`], used by
//! [`Migrator`].
//!
//! Parameters and results are [`Value`]s, built with [`params!`]. Rows convert
//! through [`FromRow`] into tuples, [`DynamicRow`] or your own types.
//!
//! Executors are not a security boundary: a method does not check that the
//! statement it receives matches its name. Bind untrusted data as parameters
//! and never build SQL text from it.
//!
//! # Features
//!
//! No database adapter is enabled by default.
//!
//! | Database | SQLx | Diesel Async |
//! |---|---|---|
//! | SQLite | `sqlx-sqlite` | `diesel-sqlite` |
//! | PostgreSQL | `sqlx-postgres` | `diesel-postgres` |
//! | MySQL | `sqlx-mysql` | `diesel-mysql` |
//!
//! * `sqlx-all` and `diesel-all` enable all three databases of one driver.
//! * `full` enables all six adapters.
//! * `uniquery` accepts Uniquery's builders and nodes as inputs.
//! * `derive` adds `#[derive(FromRow)]`.
//! * `chrono` and `uuid` decode columns into those types.
//! * `uniquery-types` (default) enables `uniquery` with its decimal, UUID,
//!   JSON and date and time values.
//!
//! # Example
//!
//! Application code names the target and capabilities it needs, so it works
//! with either driver:
//!
//! ```
//! use unidatabase::{ExecuteInsert, ExecuteSearch, Sqlite, Transactionable, params};
//!
//! async fn add_user<D>(db: &mut D, name: String) -> Result<Vec<(i64, String)>, D::Error>
//! where
//!     D: Transactionable<Target = Sqlite>,
//!     D::Transaction: ExecuteInsert + ExecuteSearch,
//! {
//!     db.transaction(async move |tx| {
//!         let sql = "INSERT INTO users (name) VALUES (?)";
//!         tx.execute_insert((sql, params![name])).await?;
//!         tx.execute_search("SELECT id, name FROM users").await
//!     })
//!     .await
//! }
//! ```
//!
//! # Other backends
//!
//! Implement [`Context`] and [`Driver`] to get the statement capabilities that
//! your target supports.

#![deny(missing_docs)]

pub mod adapter;
pub mod builder;

pub mod interface;
pub use interface::*;

/// Implements [`FromRow`] for a struct with named fields.
#[cfg(feature = "derive")]
pub use unidatabase_derive::FromRow;

/// Compiles the examples of the README and the documentation as part of `cargo test`.
#[cfg(all(doctest, feature = "derive", feature = "sqlx-sqlite"))]
#[allow(rustdoc::invalid_codeblock_attributes)] // Docweave shows `title="..."`.
mod doctests {
    macro_rules! pages {
        ($($name:ident $path:literal)+) => {$(
            #[doc = include_str!($path)]
            struct $name;
        )+};
    }

    pages! {
        Readme "../../../README.md"
        HowItWorks "../../../docs/getting-started/how-it-works.md"
        Installation "../../../docs/getting-started/installation.md"
        QuickStart "../../../docs/getting-started/quick-start.md"
        Errors "../../../docs/guides/errors.md"
        Migrations "../../../docs/guides/migrations.md"
        PortableCode "../../../docs/guides/portable-code.md"
        ReadingRows "../../../docs/guides/reading-rows.md"
        RunningQueries "../../../docs/guides/running-queries.md"
        Transactions "../../../docs/guides/transactions.md"
        Index "../../../docs/index.md"
        Values "../../../docs/reference/values.md"
    }
}
