//! Backend-neutral database capabilities for Uniquery.
//!
//! Uniquery owns query construction and SQL compilation. Unidatabase owns
//! operation capabilities, pool acquisition, transaction lifecycle, dynamic
//! rows and values, and backend adapters.
//!
//! # Architecture
//!
//! * [`capabilities`] defines small, independent traits such as
//!   [`Searchable`](capabilities::Searchable) and
//!   [`Insertable`](capabilities::Insertable). A backend implements only what
//!   it supports, and application code asks for only what it needs.
//! * [`contexts`] defines how execution contexts are obtained:
//!   [`Poolable`] hands out connections and [`Transactionable`] runs a
//!   callback inside a transaction.
//! * [`data`] holds the owned, backend-neutral [`DatabaseValue`],
//!   [`DynamicRow`] and operation result types.
//! * [`error`] provides an optional normalized [`Error`] / [`ErrorKind`] pair.
//! * [`adapters`] contains the feature-gated backend implementations.
//!
//! # Writing backend-agnostic code
//!
//! Because capabilities are separate traits, functions can state exactly what
//! they require and work with a pool, a pooled connection or a transaction
//! alike:
//!
//! ```
//! use unidatabase::capabilities::RawExecutable;
//!
//! /// Needs nothing but the ability to run raw SQL.
//! async fn enable_foreign_keys<C: RawExecutable>(db: &mut C) -> Result<(), C::Error> {
//!     db.execute_raw("PRAGMA foreign_keys = ON").await?;
//!     Ok(())
//! }
//! ```
//!
//! # Features
//!
//! Adapters are enabled through Cargo features: `sqlx-sqlite` and
//! `diesel-sqlite` provide working SQLite adapters; the PostgreSQL and MySQL
//! features are reserved for adapters that are not implemented yet.

#![deny(missing_docs)]

pub mod adapters;
pub mod capabilities;
pub mod contexts;
pub mod data;
pub mod error;

pub use contexts::{Poolable, Transactionable};
pub use data::{
    ColumnInfo, DatabaseRow, DatabaseValue, DeleteResult, DynamicRow, InsertResult, MergeResult,
    UpdateResult,
};
pub use error::{Error, ErrorKind};
