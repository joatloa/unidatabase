//! Executors built on [Diesel Async](https://docs.rs/diesel-async).
//!
//! Each database is enabled by its own Cargo feature: `diesel-sqlite`,
//! `diesel-postgres` and `diesel-mysql`. The executors are a connection, a
//! `deadpool` pool of connections and a connection checked out of that pool.
//!
//! # Following a call
//!
//! A capability calls a [`Driver`](crate::interface::Driver) method, which the
//! `executors!` macro implements by calling the function of the same name in
//! the database's module, such as `sqlite.rs`.
//!
//! # Transactions
//!
//! Every executor implements [`Transactionable`](crate::interface::Transactionable).
//! The callback receives the plain connection, and a transaction started on it
//! inside the callback becomes a savepoint.

mod error;
mod lease;
mod macros;
mod row;

#[cfg(feature = "diesel-mysql")]
pub mod mysql;
#[cfg(feature = "diesel-postgres")]
pub mod postgres;
#[cfg(feature = "diesel-sqlite")]
pub mod sqlite;

pub use error::DieselError;
