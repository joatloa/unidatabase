//! Independent database operation capabilities.
//!
//! A backend implements only the operations it supports. These traits do not
//! inherit from a common executor trait: each implementation already has
//! access to the backend connection it needs.

use async_trait::async_trait;
use uniquery::node::query::{
    DeleteQueryNode, InsertQueryNode, MergeQueryNode, SelectQueryNode, UpdateQueryNode,
};
use uniquery::node::schema::{
    AlterTableNode, AlterTypeNode, CreateIndexNode, CreateSchemaNode, CreateTableNode,
    CreateTypeNode, CreateViewNode, DropIndexNode, DropSchemaNode, DropTableNode, DropTypeNode,
    DropViewNode, RefreshMaterializedViewNode,
};

use crate::{DatabaseRow, DeleteResult, InsertResult, MergeResult, UpdateResult};

// -------------------- Migrations --------------------

/// A backend-agnostic SQL migration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    /// Stable, ordered identifier (for example `0001_create_users`).
    pub id: String,
    /// SQL to apply this migration.
    pub up: String,
    /// SQL to reverse this migration, when supported.
    pub down: Option<String>,
}

impl Migration {
    /// Creates a migration with optional rollback SQL.
    pub fn new(
        id: impl Into<String>,
        up: impl Into<String>,
        down: Option<impl Into<String>>,
    ) -> Self {
        Self {
            id: id.into(),
            up: up.into(),
            down: down.map(Into::into),
        }
    }
}

/// A database execution context that can manage ordered SQL migrations.
#[async_trait]
pub trait Migrationable: Send {
    /// Error returned by the execution context.
    type Error: std::error::Error + Send + Sync + 'static;
    /// Returns identifiers recorded as applied.
    async fn applied_migrations(&mut self) -> Result<Vec<String>, Self::Error>;
    /// Applies a migration and records it atomically.
    async fn apply_migration(&mut self, migration: &Migration) -> Result<(), Self::Error>;
    /// Rolls back a migration with down SQL and removes its tracking record.
    async fn rollback_migration(&mut self, migration: &Migration) -> Result<(), Self::Error>;
}

/// Applies and rolls back a collection of ordered migrations.
pub struct Migrator {
    migrations: Vec<Migration>,
}

impl Migrator {
    /// Creates a migrator and validates unique, non-empty migration ids.
    pub fn new(migrations: Vec<Migration>) -> Result<Self, &'static str> {
        let mut ids = std::collections::HashSet::new();
        if migrations
            .iter()
            .any(|m| m.id.trim().is_empty() || !ids.insert(m.id.clone()))
        {
            return Err("migration identifiers must be non-empty and unique");
        }
        Ok(Self { migrations })
    }

    /// Lists migrations not yet recorded by the database, in definition order.
    pub async fn pending<D: Migrationable>(&self, db: &mut D) -> Result<Vec<Migration>, D::Error> {
        let applied = db.applied_migrations().await?;
        Ok(self
            .migrations
            .iter()
            .filter(|m| !applied.contains(&m.id))
            .cloned()
            .collect())
    }

    /// Applies all pending migrations in definition order.
    pub async fn run<D: Migrationable>(&self, db: &mut D) -> Result<(), D::Error> {
        for migration in self.pending(db).await? {
            db.apply_migration(&migration).await?;
        }
        Ok(())
    }

    /// Rolls back the latest applied migration when it has down SQL.
    pub async fn rollback<D: Migrationable>(&self, db: &mut D) -> Result<Option<String>, D::Error> {
        let applied = db.applied_migrations().await?;
        if let Some(migration) = self
            .migrations
            .iter()
            .rev()
            .find(|m| applied.contains(&m.id) && m.down.is_some())
        {
            db.rollback_migration(migration).await?;
            return Ok(Some(migration.id.clone()));
        }
        Ok(None)
    }
}

// -------------------- Raw SQL --------------------

/// Executes an arbitrary SQL string, typically for backend-specific setup or
/// statements that are not represented by Uniquery operation nodes.
///
/// This capability is intentionally optional. Non-SQL backends need not
/// implement it.
#[async_trait]
pub trait RawExecutable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Executes `sql` as-is and returns the number of affected rows.
    ///
    /// The string is sent to the database verbatim and **no parameters are
    /// bound**, so never build it from untrusted input; use the typed
    /// operation capabilities for that.
    ///
    /// # Examples
    ///
    /// Run several setup statements in order, summing the affected rows:
    ///
    /// ```
    /// use unidatabase::capabilities::RawExecutable;
    ///
    /// async fn setup<D: RawExecutable>(db: &mut D) -> Result<u64, D::Error> {
    ///     let mut affected = 0;
    ///     for sql in [
    ///         "PRAGMA foreign_keys = ON",
    ///         "CREATE TABLE IF NOT EXISTS notes (id INTEGER PRIMARY KEY, body TEXT)",
    ///         "INSERT INTO notes (body) VALUES ('hello')",
    ///     ] {
    ///         affected += db.execute_raw(sql).await?;
    ///     }
    ///     Ok(affected)
    /// }
    /// ```
    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error>;
}

// -------------------- Queries --------------------

/// Runs `SELECT` queries and returns the resulting rows.
///
/// Rows are fully fetched and owned, so they can outlive the connection.
///
/// # Examples
///
/// Generic code only states that it needs search; it works with a pool, a
/// connection or a transaction. The query node comes from Uniquery:
///
/// ```
/// use unidatabase::{DatabaseRow, DatabaseValue, capabilities::Searchable};
/// use uniquery::node::query::SelectQueryNode;
///
/// async fn names<S: Searchable>(db: &mut S, query: SelectQueryNode) -> Result<Vec<String>, S::Error> {
///     let rows = db.search(query).await?;
///     Ok(rows
///         .iter()
///         .filter_map(|row| match row.get("name") {
///             Some(DatabaseValue::String(name)) => Some(name.clone()),
///             _ => None,
///         })
///         .collect())
/// }
/// ```
#[async_trait]
pub trait Searchable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;
    /// The row type produced by [`search`](Self::search).
    type Row: DatabaseRow + Send;

    /// Compiles and runs `node`, returning every matching row.
    async fn search(&mut self, node: SelectQueryNode) -> Result<Vec<Self::Row>, Self::Error>;
}

/// Runs `INSERT` queries.
///
/// Adapters currently reject statements with a `RETURNING` clause with an
/// `Unsupported` error, because DML results are not exposed as rows yet.
///
/// # Examples
///
/// Insert a row and read back the generated id:
///
/// ```
/// use unidatabase::capabilities::Insertable;
/// use uniquery::node::query::InsertQueryNode;
///
/// async fn insert_and_get_id<D: Insertable>(
///     db: &mut D,
///     node: InsertQueryNode,
/// ) -> Result<Option<i64>, D::Error> {
///     // `None` when nothing was inserted or the backend reports no id.
///     Ok(db.insert(node).await?.last_insert_id)
/// }
/// ```
#[async_trait]
pub trait Insertable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Compiles and runs `node`, returning the affected row count and the
    /// generated row id when available.
    async fn insert(&mut self, node: InsertQueryNode) -> Result<InsertResult, Self::Error>;
}

/// Runs `UPDATE` queries.
///
/// Statements with a `RETURNING` clause are rejected by the bundled adapters.
///
/// # Examples
///
/// ```
/// use unidatabase::capabilities::Updatable;
/// use uniquery::node::query::UpdateQueryNode;
///
/// /// Returns `true` if at least one row was changed.
/// async fn changed<D: Updatable>(db: &mut D, node: UpdateQueryNode) -> Result<bool, D::Error> {
///     Ok(db.update(node).await?.rows_affected > 0)
/// }
/// ```
#[async_trait]
pub trait Updatable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Compiles and runs `node`, returning the number of updated rows.
    async fn update(&mut self, node: UpdateQueryNode) -> Result<UpdateResult, Self::Error>;
}

/// Runs `DELETE` queries.
///
/// Statements with a `RETURNING` clause are rejected by the bundled adapters.
///
/// # Examples
///
/// ```
/// use unidatabase::capabilities::Deletable;
/// use uniquery::node::query::DeleteQueryNode;
///
/// async fn purge<D: Deletable>(db: &mut D, node: DeleteQueryNode) -> Result<u64, D::Error> {
///     Ok(db.delete(node).await?.rows_affected)
/// }
/// ```
#[async_trait]
pub trait Deletable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Compiles and runs `node`, returning the number of deleted rows.
    async fn delete(&mut self, node: DeleteQueryNode) -> Result<DeleteResult, Self::Error>;
}

/// Runs `MERGE` (upsert-style) queries.
///
/// Not every backend supports `MERGE`; none of the bundled SQLite adapters
/// implement this capability.
///
/// # Examples
///
/// ```
/// use unidatabase::capabilities::Mergeable;
/// use uniquery::node::query::MergeQueryNode;
///
/// async fn upsert<D: Mergeable>(db: &mut D, node: MergeQueryNode) -> Result<u64, D::Error> {
///     Ok(db.merge(node).await?.rows_affected)
/// }
/// ```
#[async_trait]
pub trait Mergeable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Compiles and runs `node`, returning the number of affected rows.
    async fn merge(&mut self, node: MergeQueryNode) -> Result<MergeResult, Self::Error>;
}

// -------------------- Tables --------------------

/// Runs `CREATE TABLE` statements.
///
/// # Examples
///
/// Capabilities compose through trait bounds. This helper recreates a table
/// by dropping and creating it, so it requires both capabilities and the
/// two must share an error type:
///
/// ```
/// use unidatabase::capabilities::{TableCreatable, TableDroppable};
/// use uniquery::node::schema::{CreateTableNode, DropTableNode};
///
/// async fn recreate<D>(
///     db: &mut D,
///     drop: DropTableNode,
///     create: CreateTableNode,
/// ) -> Result<(), <D as TableCreatable>::Error>
/// where
///     D: TableDroppable + TableCreatable<Error = <D as TableDroppable>::Error>,
/// {
///     db.drop_table(drop).await?;
///     db.create_table(create).await
/// }
/// ```
#[async_trait]
pub trait TableCreatable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Creates the table described by `node`.
    async fn create_table(&mut self, node: CreateTableNode) -> Result<(), Self::Error>;
}

/// Runs `DROP TABLE` statements.
#[async_trait]
pub trait TableDroppable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Drops the table described by `node`.
    async fn drop_table(&mut self, node: DropTableNode) -> Result<(), Self::Error>;
}

/// Runs `ALTER TABLE` statements.
#[async_trait]
pub trait TableAlterable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Alters the table as described by `node`.
    async fn alter_table(&mut self, node: AlterTableNode) -> Result<(), Self::Error>;
}

// -------------------- Schemas --------------------

/// Runs `CREATE SCHEMA` statements.
#[async_trait]
pub trait SchemaCreatable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Creates the schema described by `node`.
    async fn create_schema(&mut self, node: CreateSchemaNode) -> Result<(), Self::Error>;
}

/// Runs `DROP SCHEMA` statements.
#[async_trait]
pub trait SchemaDroppable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Drops the schema described by `node`.
    async fn drop_schema(&mut self, node: DropSchemaNode) -> Result<(), Self::Error>;
}

// -------------------- Indexes --------------------

/// Runs `CREATE INDEX` statements.
#[async_trait]
pub trait IndexCreatable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Creates the index described by `node`.
    async fn create_index(&mut self, node: CreateIndexNode) -> Result<(), Self::Error>;
}

/// Runs `DROP INDEX` statements.
#[async_trait]
pub trait IndexDroppable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Drops the index described by `node`.
    async fn drop_index(&mut self, node: DropIndexNode) -> Result<(), Self::Error>;
}

// -------------------- Views --------------------

/// Runs `CREATE VIEW` statements.
#[async_trait]
pub trait ViewCreatable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Creates the view described by `node`.
    async fn create_view(&mut self, node: CreateViewNode) -> Result<(), Self::Error>;
}

/// Runs `DROP VIEW` statements.
#[async_trait]
pub trait ViewDroppable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Drops the view described by `node`.
    async fn drop_view(&mut self, node: DropViewNode) -> Result<(), Self::Error>;
}

/// Runs `REFRESH MATERIALIZED VIEW` statements.
#[async_trait]
pub trait MaterializedViewRefreshable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Refreshes the materialized view described by `node`.
    async fn refresh_materialized_view(
        &mut self,
        node: RefreshMaterializedViewNode,
    ) -> Result<(), Self::Error>;
}

// -------------------- Types --------------------

/// Runs `CREATE TYPE` statements.
#[async_trait]
pub trait TypeCreatable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Creates the type described by `node`.
    async fn create_type(&mut self, node: CreateTypeNode) -> Result<(), Self::Error>;
}

/// Runs `DROP TYPE` statements.
#[async_trait]
pub trait TypeDroppable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Drops the type described by `node`.
    async fn drop_type(&mut self, node: DropTypeNode) -> Result<(), Self::Error>;
}

/// Runs `ALTER TYPE` statements.
#[async_trait]
pub trait TypeAlterable: Send {
    /// The error returned by this capability.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Alters the type as described by `node`.
    async fn alter_type(&mut self, node: AlterTypeNode) -> Result<(), Self::Error>;
}
