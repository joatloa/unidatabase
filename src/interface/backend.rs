//! What kind of database sits behind an executor.
//!
//! A [`Target`] is a compile-time description of a database: what an input has
//! to compile into, and which dialect it speaks. Optional database features are
//! marker traits on the target, so that for example `MERGE` cannot be requested
//! from SQLite.

use crate::interface::{Context, Statement};

// -------------------- Adapters and Dialects --------------------

/// Identifies the driver library behind an executor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Adapter {
    /// SQLx.
    Sqlx,
    /// Diesel Async.
    Diesel,
    /// Anything else.
    Other,
}

/// Identifies the language a database speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Dialect {
    /// MySQL.
    MySql,
    /// PostgreSQL.
    Postgres,
    /// SQLite.
    Sqlite,
    /// A dialect without a built-in variant, or a database without SQL.
    Other,
}

// -------------------- Targets --------------------

/// A kind of database that inputs compile for.
///
/// # Examples
///
/// A database that is not SQL-based chooses its own compiled form:
///
/// ```
/// use unidatabase::{Dialect, Target};
///
/// struct KeyValue;
///
/// enum Plan {
///     Get(Vec<u8>),
/// }
///
/// impl Target for KeyValue {
///     type Compiled = Plan;
///     const DIALECT: Dialect = Dialect::Other;
/// }
/// ```
pub trait Target: 'static {
    /// What capabilities of this target accept.
    type Compiled: Send + 'static;

    /// The dialect of this target.
    const DIALECT: Dialect;
}

/// A [`Target`] that consumes SQL [`Statement`]s.
///
/// Implemented automatically.
pub trait SqlTarget: Target<Compiled = Statement> {}

impl<T: Target<Compiled = Statement>> SqlTarget for T {}

/// The MySQL target.
#[derive(Debug, Clone, Copy, Default)]
pub struct MySql;

/// The PostgreSQL target.
#[derive(Debug, Clone, Copy, Default)]
pub struct Postgres;

/// The SQLite target.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sqlite;

impl Target for MySql {
    type Compiled = Statement;
    const DIALECT: Dialect = Dialect::MySql;
}

impl Target for Postgres {
    type Compiled = Statement;
    const DIALECT: Dialect = Dialect::Postgres;
}

impl Target for Sqlite {
    type Compiled = Statement;
    const DIALECT: Dialect = Dialect::Sqlite;
}

// -------------------- Dialect Capabilities --------------------

/// The target has `CREATE SCHEMA` and `DROP SCHEMA`.
pub trait SupportsSchemas: Target {}

/// The target has `MERGE`.
pub trait SupportsMerge: Target {}

/// The target has `RETURNING` on `INSERT`, `UPDATE` and `DELETE`.
///
/// MySQL does not. MariaDB, which uses the same drivers, has it on some
/// statements: run those with
/// [`execute_sql_returning`](crate::interface::ExecuteSql::execute_sql_returning).
pub trait SupportsReturning: Target {}

/// The target has user-defined types.
pub trait SupportsTypes: Target {}

/// The target has materialized views.
pub trait SupportsMaterializedViews: Target {}

impl SupportsSchemas for MySql {}
impl SupportsSchemas for Postgres {}
impl SupportsMerge for Postgres {}
impl SupportsReturning for Postgres {}
impl SupportsReturning for Sqlite {}
impl SupportsTypes for Postgres {}
impl SupportsMaterializedViews for Postgres {}

// -------------------- Backend --------------------

/// Runtime identity of an executor, for code that branches on it.
///
/// Implemented automatically for every [`Context`].
pub trait Backend {
    /// The driver library.
    const ADAPTER: Adapter;
    /// The database dialect.
    const DIALECT: Dialect;
}

impl<C: Context> Backend for C {
    const ADAPTER: Adapter = <C as Context>::ADAPTER;
    const DIALECT: Dialect = <C::Target as Target>::DIALECT;
}
