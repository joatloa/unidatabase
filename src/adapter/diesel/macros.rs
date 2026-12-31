//! The trait implementations, which are the same for every Diesel database.

// -------------------- Trait implementations --------------------

/// Implements the interface for the executors of one database.
///
/// The invoking module must define `fetch`, `rows`, `run` and `begin`, each taking the
/// database's connection, and implement `MigrationConnection` for it.
macro_rules! executors {
    (
        connection: $Connection:ty,
        target: $Target:ty,
    ) => {
        // ----- Capabilities, for each of the three executors

        executors!(@one $Connection, $Target, $Connection);
        executors!(@one $Connection, $Target,
            ::diesel_async::pooled_connection::deadpool::Object<$Connection>);
        executors!(@one $Connection, $Target,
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
            type Guard<'a> = Pooled<'a>;

            async fn lease(
                &mut self,
            ) -> Result<Self::Guard<'_>, $crate::adapter::diesel::DieselError> {
                Ok(Pooled(self))
            }
        }

        impl Lease<$Connection> for ::diesel_async::pooled_connection::deadpool::Pool<$Connection> {
            type Guard<'a> = Owned;

            async fn lease(
                &mut self,
            ) -> Result<Self::Guard<'_>, $crate::adapter::diesel::DieselError> {
                let object = $crate::interface::Poolable::acquire(self).await?;
                Ok(Owned(Some(object)))
            }
        }

        /// A checked out `Object`, which is only `None` once it is discarded.
        pub(crate) struct Owned(
            Option<::diesel_async::pooled_connection::deadpool::Object<$Connection>>,
        );

        impl ::std::ops::Deref for Owned {
            type Target = $Connection;

            fn deref(&self) -> &$Connection {
                self.0.as_ref().expect("the connection was discarded")
            }
        }

        impl ::std::ops::DerefMut for Owned {
            fn deref_mut(&mut self) -> &mut $Connection {
                self.0.as_mut().expect("the connection was discarded")
            }
        }

        /// Removes the connection from the pool and closes it at once. Marking it
        /// as broken is not enough, since the pool only looks when it hands the
        /// connection out again.
        impl Discard for Owned {
            fn discard(&mut self) {
                if let Some(object) = self.0.take() {
                    drop(::diesel_async::pooled_connection::deadpool::Object::<$Connection>::take(object));
                }
            }
        }

        /// A borrowed `Object` that can still be discarded.
        pub(crate) struct Pooled<'a>(
            &'a mut ::diesel_async::pooled_connection::deadpool::Object<$Connection>,
        );

        impl ::std::ops::Deref for Pooled<'_> {
            type Target = $Connection;

            fn deref(&self) -> &$Connection {
                self.0
            }
        }

        impl ::std::ops::DerefMut for Pooled<'_> {
            fn deref_mut(&mut self) -> &mut $Connection {
                self.0
            }
        }

        impl Discard for Pooled<'_> {
            /// The caller still holds the connection, so it can only be marked as
            /// broken. The pool closes it instead of handing it out again.
            fn discard(&mut self) {
                <$Connection as AsyncConnection>::TransactionManager::transaction_manager_status_mut(
                    &mut **self.0,
                )
                .set_in_error();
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

    (@one $Connection:ty, $Target:ty, $Executor:ty) => {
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

            fn fetch_stream(
                &mut self,
                statement: $crate::interface::Statement,
            ) -> impl ::futures_core::Stream<
                Item = Result<$crate::interface::DynamicRow, Self::Error>,
            > + Send {
                ::async_stream::try_stream! {
                    let mut connection = Lease::<$Connection>::lease(self).await?;

                    for await row in rows(&mut connection, statement) {
                        yield row?;
                    }
                }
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
                use ::diesel_async::{AsyncConnection, TransactionManager};
                type Manager = <$Connection as AsyncConnection>::TransactionManager;

                // Only the guards that are not references need `mut` here.
                #[allow(unused_mut)]
                let mut connection = Lease::<$Connection>::lease(self).await?;
                begin(&mut connection, options).await?;

                match $crate::interface::TransactionCallback::call(callback, &mut *connection).await {
                    Ok(value) => {
                        Manager::commit_transaction(&mut *connection)
                            .await
                            .map_err(Self::Error::from)?;
                        Ok(value)
                    }
                    Err(error) => match Manager::rollback_transaction(&mut *connection).await {
                        Ok(()) => Err(error),
                        // The callback's error likely broke the transaction, or
                        // explains why the database already rolled it back.
                        Err(::diesel::result::Error::BrokenTransactionManager) => Err(error),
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
                let mut connection = Session::new(Lease::<$Connection>::lease(self).await?);
                let outcome = migrations::applied::<$Connection>(&mut connection, history).await;
                connection.finish();

                outcome
            }

            async fn apply_pending(
                &mut self,
                history: &$crate::interface::MigrationHistory,
                pending: &[$crate::interface::Migration],
            ) -> Result<(), Self::Error> {
                let mut connection = Session::new(Lease::<$Connection>::lease(self).await?);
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
                let mut connection = Session::new(Lease::<$Connection>::lease(self).await?);
                let outcome =
                    migrations::rollback::<$Connection>(&mut connection, history, migration).await;
                connection.finish();

                outcome
            }
        }
    };
}

pub(crate) use executors;
