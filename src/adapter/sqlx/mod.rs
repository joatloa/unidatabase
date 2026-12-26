//! Executors built on [SQLx](https://docs.rs/sqlx).
//!
//! SQLx's own types are the executors: a pool, a pooled connection, a plain
//! connection and a transaction all have every capability of their database.
//!
//! # Following a call
//!
//! A capability such as `execute_search` calls a [`Driver`] method, implemented
//! by the `executors!` macro in this module, which calls the function of the
//! same name in the database's module, such as `sqlite.rs`.
//!
//! # Transactions
//!
//! All four executors are [`Transactionable`]. The callback receives the
//! database's plain connection. Starting a transaction inside one creates a
//! savepoint.
//!
//! [`Driver`]: crate::interface::Driver
//! [`Transactionable`]: crate::interface::Transactionable

mod error;
mod lease;
mod macros;

#[cfg(feature = "sqlx-mysql")]
pub mod mysql;
#[cfg(feature = "sqlx-postgres")]
pub mod postgres;
#[cfg(feature = "sqlx-sqlite")]
pub mod sqlite;

pub use error::SqlxError;
