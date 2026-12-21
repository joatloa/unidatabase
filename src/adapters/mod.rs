//! Backend adapters.
//!
//! Adapters implement the traits in [`capabilities`](crate::capabilities) and
//! [`contexts`](crate::contexts) for concrete database drivers. They are
//! feature-gated so only the drivers you use are compiled.

#[cfg(any(
    feature = "sqlx-sqlite",
    feature = "diesel-sqlite",
    feature = "sqlx-postgres",
    feature = "sqlx-mysql",
    feature = "diesel-postgres",
    feature = "diesel-mysql"
))]
pub(crate) mod common;

/// Adapters built on [SQLx](https://docs.rs/sqlx).
///
/// Each backend is enabled by its own Cargo feature (`sqlx-sqlite`, ...).
#[cfg(any(
    feature = "sqlx-sqlite",
    feature = "sqlx-postgres",
    feature = "sqlx-mysql"
))]
pub mod sqlx;

/// Adapters built on [Diesel Async](https://docs.rs/diesel-async).
///
/// Each backend is enabled by its own Cargo feature (`diesel-sqlite`, ...).
#[cfg(any(
    feature = "diesel-sqlite",
    feature = "diesel-postgres",
    feature = "diesel-mysql"
))]
pub mod diesel;
