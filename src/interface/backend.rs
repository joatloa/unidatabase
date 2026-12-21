//! Runtime identity of an execution context's database integration.
//!
//! Capabilities describe what an execution context can do. [`Backend`]
//! identifies the adapter and SQL dialect that provide those capabilities.

/// Identifies the database adapter implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Adapter {
    /// SQLx adapter.
    Sqlx,
    /// Diesel Async adapter.
    Diesel,
    /// An adapter not represented by the built-in variants.
    Other,
}

/// Identifies the SQL dialect used by a database adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dialect {
    /// MySQL dialect.
    MySql,
    /// PostgreSQL dialect.
    Postgres,
    /// SQLite dialect.
    Sqlite,
    /// A dialect not represented by the built-in variants.
    Other,
}

/// Identifies the adapter and SQL dialect behind an execution context.
///
/// This trait is independent of operation capabilities. Consumers can use its
/// associated constants for exhaustive, type-safe runtime matching.
pub trait Backend {
    /// Runtime identity of the adapter.
    const ADAPTER: Adapter;

    /// Runtime identity of the SQL dialect.
    const DIALECT: Dialect;
}
