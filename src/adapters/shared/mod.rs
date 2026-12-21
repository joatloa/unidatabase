//! Everything the adapters share: the driver and context abstractions, the
//! capability implementations, migrations, compilation and parameters.

mod capabilities;
mod driver;
mod error;
mod migration;
mod statement;

#[cfg(any(
    feature = "sqlx-postgres",
    feature = "sqlx-mysql",
    feature = "diesel-postgres",
    feature = "diesel-mysql"
))]
pub(crate) use driver::SupportsSchemas;
pub(crate) use driver::{Driver, ExecOutcome, ExecutionContext};
#[cfg(any(feature = "sqlx-postgres", feature = "diesel-postgres"))]
pub(crate) use driver::{SupportsMaterializedViews, SupportsMerge, SupportsTypes};
pub(crate) use error::AdapterError;
pub(crate) use migration::SELECT_MIGRATION_IDS;
pub(crate) use statement::{DatabaseParam, compile_dialect, database_params};
