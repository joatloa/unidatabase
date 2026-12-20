//! Diesel Async adapters, split by SQL dialect/backend.

#[cfg(feature = "diesel-mysql")]
pub mod mysql;
#[cfg(feature = "diesel-postgres")]
pub mod postgres;
#[cfg(feature = "diesel-sqlite")]
pub mod sqlite;

#[cfg(feature = "diesel-sqlite")]
pub use sqlite::{
    DieselSqliteConnection, DieselSqliteError, DieselSqlitePool, DieselSqliteRawConnection,
};
