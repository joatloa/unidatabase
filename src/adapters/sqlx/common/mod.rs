//! Shared SQLx execution, error mapping, connection and transaction support.

mod contexts;
mod error;
mod execution;

pub use error::SqlxError;
#[cfg(any(feature = "sqlx-postgres", feature = "sqlx-mysql"))]
pub(crate) use execution::SqlxDriver;
pub(crate) use execution::{SqlxBackend, execute_on, raw_on, search_on};
