//! SQLx adapters.

#[cfg(feature = "sqlx-sqlite")]
pub mod sqlite;

#[cfg(feature = "sqlx-sqlite")]
pub use sqlite::{
    SqlxSqliteConnection, SqlxSqliteError, SqlxSqlitePool, SqlxSqliteTransaction,
    connect_sqlite_pool, in_memory_sqlite_pool,
};
