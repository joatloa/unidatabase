//! Shared SQL compilation, parameter conversion and capability plumbing for adapters.

mod capabilities;
mod compilation;
mod error;
mod parameters;
mod runner;

pub(crate) use capabilities::impl_adapter_capabilities;
#[cfg(any(feature = "sqlx-postgres", feature = "diesel-postgres"))]
pub(crate) use capabilities::impl_mergeable_capability;
pub(crate) use capabilities::impl_schema_capability;
#[cfg(any(
    feature = "sqlx-postgres",
    feature = "sqlx-mysql",
    feature = "diesel-postgres",
    feature = "diesel-mysql"
))]
pub(crate) use capabilities::impl_server_schema_capabilities;
pub(crate) use compilation::compile_dialect;
pub(crate) use error::{AdapterError, reject_returning};
pub(crate) use parameters::{DatabaseParam, database_params};
pub(crate) use runner::{AdapterRunner, ExecOutcome};
