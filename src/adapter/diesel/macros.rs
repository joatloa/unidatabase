//! The trait implementations, which are the same for every Diesel database.

// -------------------- Migration tracking --------------------

pub(crate) const CREATE_MIGRATION_TABLE: &str =
    "CREATE TABLE IF NOT EXISTS __unidatabase_migrations (id VARCHAR(255) PRIMARY KEY)";

pub(crate) const SELECT_MIGRATIONS: &str = "SELECT id FROM __unidatabase_migrations ORDER BY id";

/// Whether `rows`, the result of [`SELECT_MIGRATIONS`], contains `id`.
#[cfg(any(feature = "diesel-postgres", feature = "diesel-mysql"))]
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
        connection: $Connection:ty,
        target: $Target:ty,
        placeholder: $placeholder:literal,
    ) => {
        // ----- Capabilities, for each of the three executors

        executors!(@one $Connection, $Target, $placeholder, $Connection);
        executors!(@one $Connection, $Target, $placeholder,
            ::diesel_async::pooled_connection::deadpool::Object<$Connection>);
        executors!(@one $Connection, $Target, $placeholder,
            ::diesel_async::pooled_connection::deadpool::Pool<$Connection>);

        // ----- Leasing

        impl Lease<$Connection> for $Connection {
            type Guard<'a> = &'a mut $Connection;

            async fn lease(
                &mut self,
            ) -> Result<Self::Guard<'_>, $crate::adapter::diesel::DieselError> {
                Ok(self)
            }
        }

        impl Lease<$Connection>
            for ::diesel_async::pooled_connection::deadpool::Object<$Connection>
        {
            type Guard<'a> = &'a mut $Connection;

            async fn lease(
                &mut self,
            ) -> Result<Self::Guard<'_>, $crate::adapter::diesel::DieselError> {
                Ok(&mut **self)
            }
        }

        impl Lease<$Connection> for ::diesel_async::pooled_connection::deadpool::Pool<$Connection> {
            type Guard<'a> = ::diesel_async::pooled_connection::deadpool::Object<$Connection>;

            async fn lease(
                &mut self,
            ) -> Result<Self::Guard<'_>, $crate::adapter::diesel::DieselError> {
                $crate::interface::Poolable::acquire(self).await
            }
        }

        // ----- Pooling

        impl $crate::interface::Poolable
            for ::diesel_async::pooled_connection::deadpool::Pool<$Connection>
        {
            type Connection =
                ::diesel_async::pooled_connection::deadpool::Object<$Connection>;

            async fn acquire(&self) -> Result<Self::Connection, Self::Error> {
                self.get()
                    .await
                    .map_err(|error| {
                        $crate::adapter::diesel::DieselError::Pool(error.to_string())
                    })
            }
        }
    };

    (@one $Connection:ty, $Target:ty, $placeholder:literal, $Executor:ty) => {
        // ----- Context

        impl $crate::interface::Context for $Executor {
            type Target = $Target;
            type Error = $crate::adapter::diesel::DieselError;

            const ADAPTER: $crate::interface::Adapter = $crate::interface::Adapter::Diesel;
        }

        // ----- Driver: each method leases a connection and calls the function of the same name

        impl $crate::interface::Driver for $Executor {
            async fn fetch(
                &mut self,
                statement: $crate::interface::Statement,
            ) -> Result<Vec<$crate::interface::DynamicRow>, Self::Error> {
                let mut connection = Lease::<$Connection>::lease(self).await?;

                fetch(&mut connection, statement).await
            }

            async fn run(
                &mut self,
                statement: $crate::interface::Statement,
            ) -> Result<u64, Self::Error> {
                let mut connection = Lease::<$Connection>::lease(self).await?;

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
                let mut connection = Lease::<$Connection>::lease(self).await?;

                ::diesel_async::AsyncConnection::transaction::<T, Self::Error, _>(
                    &mut *connection,
                    async move |transaction| callback(transaction).await,
                )
                .await
            }
        }

        // ----- Migrations

        impl $crate::interface::ExecuteMigration for $Executor {
            async fn applied_migrations(&mut self) -> Result<Vec<String>, Self::Error> {
                let mut connection = Lease::<$Connection>::lease(self).await?;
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
                let mut connection = Lease::<$Connection>::lease(self).await?;

                migrate(&mut connection, migrations).await
            }

            async fn apply_migration(
                &mut self,
                migration: &$crate::interface::Migration,
            ) -> Result<(), Self::Error> {
                let script = migration.up.clone();

                let record = $crate::interface::Statement::new(
                    concat!(
                        "INSERT INTO __unidatabase_migrations (id) VALUES (",
                        $placeholder,
                        ")"
                    ),
                    $crate::params![migration.id.as_str()],
                );

                let mut connection = Lease::<$Connection>::lease(self).await?;
                run(&mut connection, CREATE_MIGRATION_TABLE.into()).await?;

                ::diesel_async::AsyncConnection::transaction::<(), Self::Error, _>(
                    &mut *connection,
                    async move |transaction| {
                        run_script(transaction, &script).await?;
                        run(transaction, record).await?;
                        Ok(())
                    },
                )
                .await
            }

            async fn rollback_migration(
                &mut self,
                migration: &$crate::interface::Migration,
            ) -> Result<(), Self::Error> {
                let Some(script) = migration.down.clone() else {
                    return Ok(());
                };

                let record = $crate::interface::Statement::new(
                    concat!(
                        "DELETE FROM __unidatabase_migrations WHERE id = ",
                        $placeholder
                    ),
                    $crate::params![migration.id.as_str()],
                );

                let mut connection = Lease::<$Connection>::lease(self).await?;
                run(&mut connection, CREATE_MIGRATION_TABLE.into()).await?;

                ::diesel_async::AsyncConnection::transaction::<(), Self::Error, _>(
                    &mut *connection,
                    async move |transaction| {
                        run_script(transaction, &script).await?;
                        run(transaction, record).await?;
                        Ok(())
                    },
                )
                .await
            }
        }
    };
}

pub(crate) use executors;
