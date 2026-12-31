//! The trait implementations, which are the same for every SQLx database.

// -------------------- Trait implementations --------------------

/// Implements the interface for the executors of one database.
///
/// The invoking module must define `fetch`, `rows`, `run` and `begin`, each taking the
/// database's connection, and implement `MigrationConnection` for it.
macro_rules! executors {
    (
        database: $Database:ty,
        connection: $Connection:ty,
        target: $Target:ty,
    ) => {
        // ----- Capabilities, for each of the four executors

        executors!(@one $Database, $Connection, $Target, ::sqlx::Pool<$Database>);
        executors!(@one $Database, $Connection, $Target,
            ::sqlx::pool::PoolConnection<$Database>);
        executors!(@one $Database, $Connection, $Target,
            ::sqlx::Transaction<'_, $Database>);
        executors!(@one $Database, $Connection, $Target, $Connection);

        // ----- Pooling

        impl $crate::interface::Poolable for ::sqlx::Pool<$Database> {
            type Connection = ::sqlx::pool::PoolConnection<$Database>;

            async fn acquire(&self) -> Result<Self::Connection, Self::Error> {
                Ok(::sqlx::Pool::acquire(self).await?)
            }
        }
    };

    (@one $Database:ty, $Connection:ty, $Target:ty, $Executor:ty) => {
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

            fn fetch_stream(
                &mut self,
                statement: $crate::interface::Statement,
            ) -> impl ::futures_core::Stream<
                Item = Result<$crate::interface::DynamicRow, Self::Error>,
            > + Send {
                ::async_stream::try_stream! {
                    let mut connection = Lease::<$Database>::lease(self).await?;

                    for await row in rows(&mut connection, statement) {
                        yield row?;
                    }
                }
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

            async fn transaction_with<T, E, F>(
                &mut self,
                options: $crate::interface::TransactionOptions,
                callback: F,
            ) -> Result<T, E>
            where
                T: Send,
                E: From<Self::Error> + Send,
                F: for<'a> AsyncFnOnce(&'a mut Self::Transaction) -> Result<T, E>
 + $crate::interface::TransactionCallback<Self::Transaction, T, E>,
            {
                // Only the guards that are not references need `mut` here.
                #[allow(unused_mut)]
                let mut connection = Lease::<$Database>::lease(self)
                    .await
                    .map_err(Self::Error::from)?;
                let mut transaction = begin(&mut connection, options).await?;

                match $crate::interface::TransactionCallback::call(callback, &mut *transaction).await {
                    Ok(value) => {
                        transaction.commit().await.map_err(Self::Error::from)?;
                        Ok(value)
                    }
                    Err(error) => match transaction.rollback().await {
                        Ok(()) => Err(error),
                        // The database already rolled back, which the callback's
                        // error explains.
                        Err(failure) if $crate::adapter::is_rolled_back(&failure) => Err(error),
                        Err(failure) => Err(Self::Error::Rollback(failure).into()),
                    },
                }
            }
        }

        // ----- Migrations

        impl $crate::interface::ExecuteMigration for $Executor {
            async fn applied_migrations(
                &mut self,
                history: &$crate::interface::MigrationHistory,
            ) -> Result<Vec<String>, Self::Error> {
                let mut connection = Session::new(Lease::<$Database>::lease(self).await?);
                let outcome = migrations::applied::<$Connection>(&mut connection, history).await;
                connection.finish();

                outcome
            }

            async fn apply_pending(
                &mut self,
                history: &$crate::interface::MigrationHistory,
                pending: &[$crate::interface::Migration],
            ) -> Result<(), Self::Error> {
                let mut connection = Session::new(Lease::<$Database>::lease(self).await?);
                let outcome =
                    migrations::apply::<$Connection>(&mut connection, history, pending).await;
                connection.finish();

                outcome
            }

            async fn rollback_migration(
                &mut self,
                history: &$crate::interface::MigrationHistory,
                migration: &$crate::interface::Migration,
            ) -> Result<(), Self::Error> {
                let mut connection = Session::new(Lease::<$Database>::lease(self).await?);
                let outcome =
                    migrations::rollback::<$Connection>(&mut connection, history, migration).await;
                connection.finish();

                outcome
            }
        }
    };
}

pub(crate) use executors;
