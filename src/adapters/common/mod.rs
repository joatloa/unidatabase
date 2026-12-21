//! Everything the adapters share: the driver and context abstractions, the
//! capability implementations, migrations, compilation and parameters.

mod capabilities;
mod compilation;
mod context;
mod error;
mod migration;
mod parameters;

pub(crate) use compilation::compile_dialect;
#[cfg(any(
    feature = "sqlx-postgres",
    feature = "sqlx-mysql",
    feature = "diesel-postgres",
    feature = "diesel-mysql"
))]
pub(crate) use context::SupportsSchemas;
pub(crate) use context::{Driver, ExecOutcome, ExecutionContext};
#[cfg(any(feature = "sqlx-postgres", feature = "diesel-postgres"))]
pub(crate) use context::{SupportsMaterializedViews, SupportsMerge, SupportsTypes};
pub(crate) use error::AdapterError;
pub(crate) use migration::SELECT_MIGRATION_IDS;
pub(crate) use parameters::{DatabaseParam, database_params};
