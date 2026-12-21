//! Shared SQLx execution, error mapping, connection and transaction support.

mod capabilities;
mod contexts;
mod error;
mod execution;

pub use error::SqlxError;
pub(crate) use execution::{SqlxBackend, execute_on, raw_on, search_on};
