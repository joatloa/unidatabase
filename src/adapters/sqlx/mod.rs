//! Adapters built on [SQLx](https://docs.rs/sqlx).
//!
//! Each backend is enabled by its own Cargo feature (`sqlx-sqlite`,
//! `sqlx-postgres`, `sqlx-mysql`).

mod capabilities;
mod common;

#[cfg(feature = "sqlx-mysql")]
pub mod mysql;
#[cfg(feature = "sqlx-postgres")]
pub mod postgres;
#[cfg(feature = "sqlx-sqlite")]
pub mod sqlite;

pub use common::SqlxError;

#[cfg(feature = "sqlx-mysql")]
pub use mysql::{
    SqlxMySqlConnection, SqlxMySqlError, SqlxMySqlPool, SqlxMySqlTransaction, connect_mysql_pool,
};
#[cfg(feature = "sqlx-postgres")]
pub use postgres::{
    SqlxPostgresConnection, SqlxPostgresError, SqlxPostgresPool, SqlxPostgresTransaction,
    connect_postgres_pool,
};
#[cfg(feature = "sqlx-sqlite")]
pub use sqlite::{
    SqlxSqliteConnection, SqlxSqliteError, SqlxSqlitePool, SqlxSqliteTransaction,
    connect_sqlite_pool, in_memory_sqlite_pool,
};
