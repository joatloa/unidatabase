//! SQLx adapters, split by SQL dialect/backend.

#[cfg(feature = "sqlx-mysql")]
pub mod mysql;
#[cfg(feature = "sqlx-postgres")]
pub mod postgres;
#[cfg(feature = "sqlx-sqlite")]
pub mod sqlite;

#[cfg(feature = "sqlx-sqlite")]
pub use sqlite::{SqlxSqliteConnection, SqlxSqliteError, SqlxSqlitePool, SqlxSqliteTransaction};
