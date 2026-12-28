//! The trait implementations, which are the same for every SQLx database.

// -------------------- Migration tracking --------------------

pub(crate) const CREATE_MIGRATION_TABLE: &str =
    "CREATE TABLE IF NOT EXISTS __unidatabase_migrations (id VARCHAR(255) PRIMARY KEY)";

pub(crate) const SELECT_MIGRATIONS: &str = "SELECT id FROM __unidatabase_migrations ORDER BY id";

/// Whether `rows`, the result of [`SELECT_MIGRATIONS`], contains `id`.
pub(crate) fn is_recorded(rows: &[crate::interface::DynamicRow], id: &str) -> bool {
    rows.iter().any(|row| {
        matches!(row.values().first(), Some(crate::interface::Value::Text(found)) if found == id)
    })
}

// -------------------- Trait implementations --------------------

/// Implements the interface for the executors of one database.
///
/// The invoking module must define `fetch`, `run`, `run_script`,
/// `create_migration_table` and `migrate`, each taking the database's connection.
macro_rules! executors {
    (
        database: $Database:ty,
        connection: $Connection:ty,
        target: $Target:ty,
        placeholder: $placeholder:literal,
    ) => {
        // ----- Capabilities, for each of the four executors

        executors!(@one $Database, $Connection, $Target, $placeholder, ::sqlx::Pool<$Database>);
        executors!(@one $Database, $Connection, $Target, $placeholder,
            ::sqlx::pool::PoolConnection<$Database>);
        executors!(@one $Database, $Connection, $Target, $placeholder,
            ::sqlx::Transaction<'_, $Database>);
        executors!(@one $Database, $Connection, $Target, $placeholder, $Connection);

        // ----- Pooling

        impl $crate::interface::Poolable for ::sqlx::Pool<$Database> {
            type Connection = ::sqlx::pool::PoolConnection<$Database>;

            async fn acquire(&self) -> Result<Self::Connection, Self::Error> {
                Ok(::sqlx::Pool::acquire(self).await?)
            }
        }
    };

    (@one $Database:ty, $Connection:ty, $Target:ty, $placeholder:literal, $Executor:ty) => {
        // ----- Context

        impl $crate::interface::Context for $Executor {
            type Target = $Target;
            type Error = $crate::adapter::sqlx::SqlxError;

            const ADAPTER: $crate::interface::Adapter = $crate::interface::Adapter::Sqlx;
        }

        // ----- Driver: each method leases a connection and calls the function of the same name

        impl $crate::interface::Driver for $Executor {
            async fn fetch(
                &mut self,
                statement: $crate::interface::Statement,
            ) -> Result<Vec<$crate::interface::DynamicRow>, Self::Error> {
                let mut connection = Lease::<$Database>::lease(self).await?;

                fetch(&mut connection, statement).await
            }

            async fn run(
                &mut self,
                statement: $crate::interface::Statement,
            ) -> Result<u64, Self::Error> {
                let mut connection = Lease::<$Database>::lease(self).await?;

                run(&mut connection, statement).await
            }
        }

        // ----- Transactions

        impl $crate::interface::Transactionable for $Executor {
            type Transaction = $Connection;

            async fn transaction<T, F>(&mut self, callback: F) -> Result<T, Self::Error>
            where
                T: Send,
                F: Send
                    + for<'a> FnOnce(
                        &'a mut Self::Transaction,
                    )
                        -> $crate::interface::TransactionFuture<'a, T, Self::Error>,
            {
                // Only the guards that are not references need `mut` here.
                #[allow(unused_mut)]
                let mut connection = Lease::<$Database>::lease(self).await?;

                let mut transaction = ::sqlx::Connection::begin(&mut *connection).await?;

                match callback(&mut transaction).await {
                    Ok(value) => {
                        transaction.commit().await?;
                        Ok(value)
                    }
                    Err(error) => {
                        // The callback's error says why; a failed rollback would hide it.
                        let _ = transaction.rollback().await;
                        Err(error)
                    }
                }
            }
        }

        // ----- Migrations

        impl $crate::interface::ExecuteMigration for $Executor {
            async fn applied_migrations(&mut self) -> Result<Vec<String>, Self::Error> {
                let mut connection = Lease::<$Database>::lease(self).await?;
                create_migration_table(&mut connection).await?;

                let rows = fetch(&mut connection, SELECT_MIGRATIONS.into()).await?;

                rows.into_iter()
                    .map(|row| {
                        let (id,) = <(String,) as $crate::interface::FromRow>::from_row(row)?;
                        Ok(id)
                    })
                    .collect()
            }

            async fn apply_pending(
                &mut self,
                migrations: &[$crate::interface::Migration],
            ) -> Result<(), Self::Error> {
                let mut connection = Lease::<$Database>::lease(self).await?;

                migrate(&mut connection, migrations).await
            }

            async fn apply_migration(
                &mut self,
                migration: &$crate::interface::Migration,
            ) -> Result<(), Self::Error> {
                let mut connection = Lease::<$Database>::lease(self).await?;
                run(&mut connection, CREATE_MIGRATION_TABLE.into()).await?;

                let mut transaction = ::sqlx::Connection::begin(&mut *connection).await?;

                run_script(&mut transaction, &migration.up).await?;

                let record = $crate::interface::Statement::new(
                    concat!(
                        "INSERT INTO __unidatabase_migrations (id) VALUES (",
                        $placeholder,
                        ")"
                    ),
                    $crate::params![migration.id.as_str()],
                );

                run(&mut transaction, record).await?;

                transaction.commit().await?;

                Ok(())
            }

            async fn rollback_migration(
                &mut self,
                migration: &$crate::interface::Migration,
            ) -> Result<(), Self::Error> {
                let Some(down) = migration.down.as_deref() else {
                    return Ok(());
                };
                let mut connection = Lease::<$Database>::lease(self).await?;
                run(&mut connection, CREATE_MIGRATION_TABLE.into()).await?;

                let mut transaction = ::sqlx::Connection::begin(&mut *connection).await?;

                run_script(&mut transaction, down).await?;

                let record = $crate::interface::Statement::new(
                    concat!(
                        "DELETE FROM __unidatabase_migrations WHERE id = ",
                        $placeholder
                    ),
                    $crate::params![migration.id.as_str()],
                );

                run(&mut transaction, record).await?;

                transaction.commit().await?;

                Ok(())
            }
        }
    };
}

pub(crate) use executors;
