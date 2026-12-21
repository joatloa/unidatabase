//! Adapters built on [SQLx](https://docs.rs/sqlx).
//!
//! Each backend is enabled by its own Cargo feature (`sqlx-sqlite`,
//! `sqlx-postgres`, `sqlx-mysql`).

mod contexts;
mod driver;
mod error;

#[cfg(feature = "sqlx-mysql")]
pub mod mysql;
#[cfg(feature = "sqlx-postgres")]
pub mod postgres;
#[cfg(feature = "sqlx-sqlite")]
pub mod sqlite;

pub use error::SqlxError;

#[cfg(feature = "sqlx-mysql")]
pub use mysql::{SqlxMySqlConnection, SqlxMySqlError, SqlxMySqlPool, SqlxMySqlTransaction};
#[cfg(feature = "sqlx-postgres")]
pub use postgres::{
    SqlxPostgresConnection, SqlxPostgresError, SqlxPostgresPool, SqlxPostgresTransaction,
};
#[cfg(feature = "sqlx-sqlite")]
pub use sqlite::{SqlxSqliteConnection, SqlxSqliteError, SqlxSqlitePool, SqlxSqliteTransaction};
