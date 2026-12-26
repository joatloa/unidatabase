//! Ordered schema migrations.

use std::{collections::HashSet, future::Future};

use crate::interface::Context;

/// One migration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    /// Stable identifier, for example `0001_create_users`.
    pub id: String,
    /// Script that applies the migration.
    pub up: String,
    /// Script that reverses it, if it can be reversed.
    pub down: Option<String>,
}

/// An executor that tracks and runs migrations.
///
/// Scripts may contain several statements. Implementations must hand them to
/// the database in a way that understands its syntax; splitting on `;` breaks
/// triggers and string literals.
pub trait ExecuteMigration: Context {
    /// The identifiers recorded as applied.
    fn applied_migrations(
        &mut self,
    ) -> impl Future<Output = Result<Vec<String>, Self::Error>> + Send;

    /// Applies a migration and records it, atomically where the database
    /// allows it. MySQL commits schema changes implicitly.
    fn apply_migration(
        &mut self,
        migration: &Migration,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Runs the down script and removes the record. Does nothing if the
    /// migration has no down script.
    fn rollback_migration(
        &mut self,
        migration: &Migration,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
}

/// Applies and rolls back an ordered list of migrations.
///
/// # Examples
///
/// ```
/// use unidatabase::{ExecuteMigration, Migration, Migrator};
///
/// async fn migrate<D: ExecuteMigration>(db: &mut D) -> Result<(), D::Error> {
///     let migrator = Migrator::new(vec![Migration {
///         id: "0001_users".into(),
///         up: "CREATE TABLE users (id INTEGER PRIMARY KEY)".into(),
///         down: Some("DROP TABLE users".into()),
///     }])
///     .expect("ids are unique");
///
///     migrator.run(db).await
/// }
/// ```
#[derive(Debug, Clone)]
pub struct Migrator {
    migrations: Vec<Migration>,
}

impl Migrator {
    /// Creates a migrator.
    ///
    /// # Errors
    ///
    /// Fails if an identifier is empty or used twice.
    pub fn new(migrations: Vec<Migration>) -> Result<Self, &'static str> {
        let mut ids = HashSet::new();
        if migrations
            .iter()
            .any(|m| m.id.trim().is_empty() || !ids.insert(m.id.as_str()))
        {
            return Err("migration identifiers must be non-empty and unique");
        }
        Ok(Self { migrations })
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
        let applied = db.applied_migrations().await?;
        Ok(self
            .migrations
            .iter()
            .filter(|m| !applied.contains(&m.id))
            .collect())
    }

    /// Applies every pending migration.
    ///
    /// # Errors
    ///
    /// Stops at the first migration that fails.
    pub async fn run<D: ExecuteMigration>(&self, db: &mut D) -> Result<(), D::Error> {
        for migration in self.pending(db).await? {
            db.apply_migration(migration).await?;
        }
        Ok(())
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
        let applied = db.applied_migrations().await?;
        let latest = self
            .migrations
            .iter()
            .rev()
            .find(|m| m.down.is_some() && applied.contains(&m.id));
        match latest {
            Some(migration) => {
                db.rollback_migration(migration).await?;
                Ok(Some(migration.id.clone()))
            }
            None => Ok(None),
        }
    }
}
