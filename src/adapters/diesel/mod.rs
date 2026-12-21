//! Adapters built on [Diesel Async](https://docs.rs/diesel-async).
//!
//! Each backend is enabled by its own Cargo feature (`diesel-sqlite`,
//! `diesel-postgres`, `diesel-mysql`).

mod contexts;
mod driver;
mod error;

#[cfg(feature = "diesel-mysql")]
pub mod mysql;
#[cfg(feature = "diesel-postgres")]
pub mod postgres;
#[cfg(feature = "diesel-sqlite")]
pub mod sqlite;

pub use error::DieselError;

#[cfg(feature = "diesel-sqlite")]
pub use sqlite::{
    DieselSqliteConnection, DieselSqliteError, DieselSqlitePool, DieselSqliteRawConnection,
};

#[cfg(feature = "diesel-postgres")]
pub use postgres::{
    DieselPostgresConnection, DieselPostgresError, DieselPostgresPool, DieselPostgresRawConnection,
};

#[cfg(feature = "diesel-mysql")]
pub use mysql::{
    DieselMySqlConnection, DieselMySqlError, DieselMySqlPool, DieselMySqlRawConnection,
};
