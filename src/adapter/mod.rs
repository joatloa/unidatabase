//! Implementations of [`interface`](crate::interface) for database drivers.
//!
//! Each driver and database sits behind its own Cargo feature.

#[cfg(any(
    feature = "sqlx-sqlite",
    feature = "sqlx-postgres",
    feature = "sqlx-mysql"
))]
pub mod sqlx;
