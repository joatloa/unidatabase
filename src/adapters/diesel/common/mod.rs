//! Shared Diesel Async execution, parameter binding and row mapping.

mod contexts;
mod error;
mod execution;

pub use error::DieselError;
#[cfg(any(feature = "diesel-postgres", feature = "diesel-mysql"))]
pub(crate) use execution::DieselDriver;
pub(crate) use execution::{
    DieselBackend, DieselValueDecode, execute_generic, execute_raw_generic, migration_ids_generic,
    search_generic,
};
