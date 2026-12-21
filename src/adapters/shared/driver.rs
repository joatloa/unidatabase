//! The two abstractions every adapter is built on.
//!
//! A [`Driver`] says how to run things on a live connection. An
//! [`ExecutionContext`] says how to obtain that connection. Every public
//! capability is implemented once, on top of the pair.
//!
//! The items here are `pub` inside a crate-private module: they appear in the
//! associated types of public impls, but code outside the crate cannot name or
//! implement them.

use std::ops::DerefMut;

use async_trait::async_trait;
use uniquery::node::{OperationNode, query::SelectQueryNode};

use crate::{Adapter, Backend, Dialect, DynamicRow};

use super::error::AdapterError;

/// Result of running a non-query statement, before conversion into a public
/// result type.
pub struct ExecOutcome {
    /// Rows changed by the statement.
    pub rows_affected: u64,
    /// A generated insert identifier, when the backend exposes one.
    pub last_insert_id: Option<i64>,
}

/// Operations a database driver performs on one live connection.
#[async_trait]
pub trait Driver: 'static {
    /// The native connection the operations run on.
    type Connection: Send;
    /// The adapter's public error type.
    type Error: AdapterError + std::error::Error + Send + Sync + 'static;

    const ADAPTER: Adapter;
    const DIALECT: Dialect;

    /// Runs a `SELECT` and decodes every row.
    async fn search(
        connection: &mut Self::Connection,
        node: SelectQueryNode,
    ) -> Result<Vec<DynamicRow>, Self::Error>;

    /// Runs a statement that returns no rows.
    ///
    /// `want_insert_id` asks for a generated insert identifier (only
    /// meaningful for INSERT).
    async fn execute(
        connection: &mut Self::Connection,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error>;

    /// Runs a raw SQL statement and returns the affected row count.
    async fn execute_raw(connection: &mut Self::Connection, sql: &str) -> Result<u64, Self::Error>;

    /// Reads the identifiers from the migration tracking table, which must
    /// already exist.
    async fn migration_ids(connection: &mut Self::Connection) -> Result<Vec<String>, Self::Error>;

    /// Runs a migration body and its tracking statement in one transaction.
    async fn run_migration(
        connection: &mut Self::Connection,
        body: &str,
        tracking: &str,
    ) -> Result<(), Self::Error>;
}

/// The error type of the driver behind a context.
pub(crate) type ContextError<T> = <<T as ExecutionContext>::Driver as Driver>::Error;

/// Anything that can provide a connection to run operations on: a connection
/// or transaction lends itself, a pool checks one out.
#[async_trait]
pub trait ExecutionContext: Send {
    /// The driver that runs operations for this context.
    type Driver: Driver;
    /// A borrowed or checked-out connection.
    type Lease<'a>: DerefMut<Target = <Self::Driver as Driver>::Connection> + Send
    where
        Self: 'a;

    /// Obtains the connection for one operation.
    async fn lease(&mut self) -> Result<Self::Lease<'_>, ContextError<Self>>;
}

impl<T: ExecutionContext> Backend for T {
    const ADAPTER: Adapter = <T::Driver as Driver>::ADAPTER;
    const DIALECT: Dialect = <T::Driver as Driver>::DIALECT;
}

// -------------------- Optional dialect features --------------------

/// The driver's database supports `CREATE SCHEMA` and `DROP SCHEMA`.
pub trait SupportsSchemas: Driver {}

/// The driver's database supports `MERGE`.
pub trait SupportsMerge: Driver {}

/// The driver's database supports user-defined types.
pub trait SupportsTypes: Driver {}

/// The driver's database supports materialized views.
pub trait SupportsMaterializedViews: Driver {}
