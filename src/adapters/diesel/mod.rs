//! Diesel Async adapters.

#[cfg(feature = "diesel-sqlite")]
pub mod sqlite;

#[cfg(feature = "diesel-sqlite")]
pub use sqlite::{
    DieselSqliteConnection, DieselSqliteError, DieselSqlitePool, DieselSqliteRawConnection,
    connect_sqlite_pool, in_memory_sqlite_pool,
};
