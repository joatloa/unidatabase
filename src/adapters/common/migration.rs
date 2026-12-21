//! Migration tracking shared by every adapter. Only the transaction itself is
//! driver-specific, see [`Driver::run_migration`].

use async_trait::async_trait;

use crate::capabilities::{Migration, Migrationable};

use super::context::{ContextError, Driver, ExecutionContext};

const CREATE_TABLE: &str =
    "CREATE TABLE IF NOT EXISTS __unidatabase_migrations (id VARCHAR(255) PRIMARY KEY)";

/// Query drivers use to implement [`Driver::migration_ids`].
pub(crate) const SELECT_MIGRATION_IDS: &str = "SELECT id FROM __unidatabase_migrations ORDER BY id";

/// Creates the tracking table if needed and returns the applied identifiers.
async fn applied<D: Driver>(connection: &mut D::Connection) -> Result<Vec<String>, D::Error> {
    D::execute_raw(connection, CREATE_TABLE).await?;
    D::migration_ids(connection).await
}

#[async_trait]
impl<T: ExecutionContext> Migrationable for T {
    type Error = ContextError<T>;

    async fn applied_migrations(&mut self) -> Result<Vec<String>, Self::Error> {
        let mut lease = self.lease().await?;
        applied::<T::Driver>(&mut *lease).await
    }

    async fn apply_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        let mut lease = self.lease().await?;
        applied::<T::Driver>(&mut *lease).await?;
        let id = migration.id.replace('\'', "''");
        let tracking = format!("INSERT INTO __unidatabase_migrations (id) VALUES ('{id}')");
        <T::Driver>::run_migration(&mut *lease, &migration.up, &tracking).await
    }

    async fn rollback_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        let Some(down) = migration.down.as_deref() else {
            return Ok(());
        };
        let mut lease = self.lease().await?;
        applied::<T::Driver>(&mut *lease).await?;
        let id = migration.id.replace('\'', "''");
        let tracking = format!("DELETE FROM __unidatabase_migrations WHERE id = '{id}'");
        <T::Driver>::run_migration(&mut *lease, down, &tracking).await
    }
}
