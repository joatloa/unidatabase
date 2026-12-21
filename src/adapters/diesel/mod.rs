//! Adapters built on [Diesel Async](https://docs.rs/diesel-async).
//!
//! Each backend is enabled by its own Cargo feature (`diesel-sqlite`,
//! `diesel-postgres`, `diesel-mysql`).

mod capabilities;
mod common;

#[cfg(feature = "diesel-mysql")]
pub mod mysql;
#[cfg(feature = "diesel-postgres")]
pub mod postgres;
#[cfg(feature = "diesel-sqlite")]
pub mod sqlite;

pub use common::DieselError;

#[cfg(feature = "diesel-sqlite")]
pub use sqlite::{
    DieselSqliteConnection, DieselSqliteError, DieselSqlitePool, DieselSqliteRawConnection,
    connect_sqlite_pool, in_memory_sqlite_pool,
};

#[cfg(feature = "diesel-postgres")]
pub use postgres::{
    DieselPostgresConnection, DieselPostgresError, DieselPostgresPool, DieselPostgresRawConnection,
    connect_postgres_pool,
};

#[cfg(feature = "diesel-mysql")]
pub use mysql::{
    DieselMySqlConnection, DieselMySqlError, DieselMySqlPool, DieselMySqlRawConnection,
    connect_mysql_pool,
};
