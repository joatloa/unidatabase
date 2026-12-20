#[cfg(any(feature = "sqlx-sqlite", feature = "diesel-sqlite"))]
pub(crate) mod common;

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
