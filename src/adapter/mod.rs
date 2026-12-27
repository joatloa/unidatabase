//! Implementations of [`interface`](crate::interface) for database drivers.
//!
//! Each driver and database sits behind its own Cargo feature.

#[cfg(any(
    feature = "sqlx-sqlite",
    feature = "sqlx-postgres",
    feature = "sqlx-mysql"
))]
pub mod sqlx;

#[cfg(any(
    feature = "diesel-sqlite",
    feature = "diesel-postgres",
    feature = "diesel-mysql"
))]
pub mod diesel;

#[cfg(any(feature = "sqlx-postgres", feature = "diesel-postgres"))]
mod numeric;

#[cfg(any(
    feature = "sqlx-sqlite",
    feature = "sqlx-postgres",
    feature = "sqlx-mysql",
    feature = "diesel-sqlite",
    feature = "diesel-postgres",
    feature = "diesel-mysql"
))]
mod columns;
