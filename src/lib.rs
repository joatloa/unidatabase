//! Backend-neutral database execution for Uniquery.
//!
//! Unidatabase provides database execution capabilities, connection and
//! transaction management, dynamic rows and values, and adapters for supported
//! database drivers.
//!
//! It complements `uniquery`, which handles query construction and SQL
//! compilation. Unidatabase takes the compiled queries and provides a
//! backend-independent interface for executing them.
//!
//! # Architecture
//!
//! * [`interface`] defines the traits for database capabilities, execution
//!   contexts and backend identity.
//! * [`data`] contains backend-neutral values, dynamic rows and operation
//!   results.
//! * [`error`] provides normalized database error types.
//! * [`adapters`] contains the feature-gated implementations for supported
//!   database drivers.
//!
//! # Features
//!
//! Adapters are enabled independently through Cargo features for SQLx and
//! Diesel Async, with support for SQLite, PostgreSQL and MySQL.
//!
//! # Example
//!
//! Application code can depend on capabilities rather than a concrete
//! database adapter:
//!
//! ```
//! use unidatabase::interface::capabilities::RawExecutable;
//!
//! async fn run_raw_query<C: RawExecutable>(
//!     db: &mut C,
//!     sql: &str,
//! ) -> Result<(), C::Error> {
//!     db.execute_raw(sql).await?;
//!     Ok(())
//! }
//! ```

#![deny(missing_docs)]

pub mod adapters;
pub mod data;
pub mod error;
pub mod interface;

pub use data::*;
pub use error::*;
pub use interface::*;
