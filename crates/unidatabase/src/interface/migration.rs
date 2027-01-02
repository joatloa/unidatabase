//! Ordered schema migrations.

use std::{collections::HashSet, future::Future};

use crate::interface::Context;

// -------------------- Migration --------------------

/// One migration.
///
/// # Examples
///
/// ```
/// use unidatabase::Migration;
///
/// let migration = Migration::new(
///     "0001_users",
///     "CREATE TABLE users (id INTEGER PRIMARY KEY)",
/// )
/// .with_down("DROP TABLE users");
///
/// assert_eq!(migration.id, "0001_users");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Migration {
    /// Stable identifier, for example `0001_create_users`.
    pub id: String,
    /// Script that applies the migration.
    pub up: String,
    /// Script that reverses it, if it can be reversed.
    pub down: Option<String>,
}

impl Migration {
    /// Creates a migration that cannot be reversed.
    pub fn new(id: impl Into<String>, up: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            up: up.into(),
            down: None,
        }
    }

    /// Adds the script that reverses the migration.
    pub fn with_down(mut self, down: impl Into<String>) -> Self {
        self.down = Some(down.into());
        self
    }

    /// Identifies the content of [`up`](Self::up), to notice later changes.
    ///
    /// Line endings do not matter, because version control may convert them.
    /// Returns `None` for an empty script, which has nothing to compare. This is
    /// not a cryptographic hash.
    pub fn checksum(&self) -> Option<String> {
        if self.up.trim().is_empty() {
            return None;
        }

        // 128-bit FNV-1a: stable across versions and needs no dependency.
        const OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
        const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
        let bytes = self.up.as_bytes();
        let hash = bytes
            .iter()
            .enumerate()
            .filter(|&(index, &byte)| !(byte == b'\r' && bytes.get(index + 1) == Some(&b'\n')))
            .fold(OFFSET, |hash, (_, &byte)| {
                (hash ^ u128::from(byte)).wrapping_mul(PRIME)
            });
        Some(format!("{hash:032x}"))
    }
}

// -------------------- History --------------------

/// The table that records which migrations were applied.
///
/// A library should keep a history of its own, so that its migrations and the
/// application's do not end up in one table. Each history also has its own lock.
///
/// # Examples
///
/// ```
/// use unidatabase::MigrationHistory;
///
/// assert_eq!(MigrationHistory::default().table(), "__unidatabase_migrations");
/// assert!(MigrationHistory::new("billing_migrations").is_ok());
/// assert!(MigrationHistory::new("billing; DROP TABLE users").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MigrationHistory {
    table: String,
}

impl MigrationHistory {
    /// Uses the table with this name, which is created when needed.
    ///
    /// # Errors
    ///
    /// Fails unless the name is 1 to 63 ASCII letters, digits and underscores
    /// and does not start with a digit.
    pub fn new(table: impl Into<String>) -> Result<Self, MigrationError> {
        let table = table.into();
        let valid = (1..=63).contains(&table.len())
            && !table.starts_with(|first: char| first.is_ascii_digit())
            && table
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        if valid {
            Ok(Self { table })
        } else {
            Err(MigrationError::InvalidTable(table))
        }
    }

    /// The name of the table.
    pub fn table(&self) -> &str {
        &self.table
    }
}

/// The table `__unidatabase_migrations`.
impl Default for MigrationHistory {
    fn default() -> Self {
        Self {
            table: "__unidatabase_migrations".to_owned(),
        }
    }
}

// -------------------- Errors --------------------

/// Migrations are invalid or could not be applied.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MigrationError {
    /// A migration has an empty identifier.
    #[error("a migration has an empty identifier")]
    EmptyId,
    /// Two migrations have the same identifier.
    #[error("two migrations are named `{0}`")]
    DuplicateId(String),
    /// The name cannot be used for a [`MigrationHistory`].
    #[error("`{0}` is not a valid name for a migration table")]
    InvalidTable(String),
    /// The script of a migration is not the one that was applied.
    #[error("migration `{0}` was changed after it was applied")]
    Changed(String),
    /// Another process held the migration lock for too long.
    #[error("timed out waiting for the migration lock")]
    LockTimeout,
}

// -------------------- Executor --------------------

/// An executor that tracks and runs migrations.
///
/// Scripts may contain several statements. Implementations must hand them to
/// the database in a way that understands its syntax; splitting on `;` breaks
/// triggers and string literals.
///
/// # Locking
///
/// The SQLx and Diesel executors hold a database lock in every method, so that
/// concurrent callers apply or roll back each migration once. PostgreSQL and
/// SQLite release it when the transaction ends.
///
/// MySQL releases it when the call returns. If the call is cancelled, a pooled
/// connection is closed instead of being reused, which releases the lock too. A
/// connection that does not come from a pool keeps the lock until you close it.
///
/// # Failed migrations
///
/// A migration and its record are written in one transaction. MySQL commits
/// implicitly on every schema change, so there a migration of several
/// statements that fails halfway is **not** rolled back, and is not recorded
/// either. Keep MySQL migrations to one schema change each, or write them so
/// that they can run again.
pub trait ExecuteMigration: Context {
    /// The identifiers recorded as applied.
    fn applied_migrations(
        &mut self,
        history: &MigrationHistory,
    ) -> impl Future<Output = Result<Vec<String>, Self::Error>> + Send;

    /// Applies, in order, whichever of `migrations` are not yet applied.
    ///
    /// Implementations should fail before applying anything if an applied
    /// migration has a different [`checksum`](Migration::checksum) now.
    fn apply_pending(
        &mut self,
        history: &MigrationHistory,
        migrations: &[Migration],
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Applies one migration. Does nothing if it is already applied.
    fn apply_migration(
        &mut self,
        history: &MigrationHistory,
        migration: &Migration,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send {
        self.apply_pending(history, std::slice::from_ref(migration))
    }

    /// Records `id` as applied without running anything, for a schema that
    /// another tool already created. Does nothing if it is already recorded.
    ///
    /// The default implementation applies a migration with an empty script.
    fn mark_applied(
        &mut self,
        history: &MigrationHistory,
        id: &str,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send {
        let migration = Migration::new(id, "");
        async move { self.apply_migration(history, &migration).await }
    }

    /// Runs the down script and removes the record. Does nothing if the
    /// migration has no down script or is not applied.
    fn rollback_migration(
        &mut self,
        history: &MigrationHistory,
        migration: &Migration,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
}

// -------------------- Migrator --------------------

/// Applies and rolls back an ordered list of migrations.
///
/// # Examples
///
/// ```
/// use unidatabase::{ExecuteMigration, Migration, Migrator};
///
/// async fn migrate<D: ExecuteMigration>(db: &mut D) -> Result<(), D::Error> {
///     let users = Migration::new("0001_users", "CREATE TABLE users (id INTEGER PRIMARY KEY)")
///         .with_down("DROP TABLE users");
///     let migrator = Migrator::new(vec![users]).expect("ids are unique");
///
///     migrator.run(db).await
/// }
/// ```
#[derive(Debug, Clone)]
pub struct Migrator {
    migrations: Vec<Migration>,
    history: MigrationHistory,
}

impl Migrator {
    /// Creates a migrator that uses the default [`MigrationHistory`].
    ///
    /// # Errors
    ///
    /// Fails if an identifier is empty or used twice.
    pub fn new(migrations: Vec<Migration>) -> Result<Self, MigrationError> {
        let mut ids = HashSet::new();
        for migration in &migrations {
            if migration.id.trim().is_empty() {
                return Err(MigrationError::EmptyId);
            }
            if !ids.insert(migration.id.as_str()) {
                return Err(MigrationError::DuplicateId(migration.id.clone()));
            }
        }
        Ok(Self {
            migrations,
            history: MigrationHistory::default(),
        })
    }

    /// Records the migrations in another table. Libraries should do this.
    pub fn with_history(mut self, history: MigrationHistory) -> Self {
        self.history = history;
        self
    }

    /// The migrations not yet applied, in definition order.
    ///
    /// # Errors
    ///
    /// Fails if the applied migrations cannot be read.
    pub async fn pending<D: ExecuteMigration>(
        &self,
        db: &mut D,
    ) -> Result<Vec<&Migration>, D::Error> {
        let applied = db.applied_migrations(&self.history).await?;
        Ok(self
            .migrations
            .iter()
            .filter(|m| !applied.contains(&m.id))
            .collect())
    }

    /// Applies every pending migration, using
    /// [`ExecuteMigration::apply_pending`] for locking.
    ///
    /// # Errors
    ///
    /// Stops at the first migration that fails. Fails before applying anything
    /// if a migration was changed after it was applied.
    pub async fn run<D: ExecuteMigration>(&self, db: &mut D) -> Result<(), D::Error> {
        db.apply_pending(&self.history, &self.migrations).await
    }

    /// Rolls back the last applied migration that has a down script, and
    /// returns its identifier.
    ///
    /// # Errors
    ///
    /// Fails if the applied migrations cannot be read or the rollback fails.
    pub async fn rollback<D: ExecuteMigration>(
        &self,
        db: &mut D,
    ) -> Result<Option<String>, D::Error> {
        let applied = db.applied_migrations(&self.history).await?;
        let latest = self
            .migrations
            .iter()
            .rev()
            .find(|m| m.down.is_some() && applied.contains(&m.id));
        match latest {
            Some(migration) => {
                db.rollback_migration(&self.history, migration).await?;
                Ok(Some(migration.id.clone()))
            }
            None => Ok(None),
        }
    }
}
