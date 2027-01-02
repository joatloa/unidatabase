//! References to pools as executors.
//!
//! Every operation acquires a connection, runs on it and returns it.

use std::future::Future;

use async_stream::stream;
use futures_core::Stream;

use crate::interface::{
    Adapter, Compiled, Context, Driver, DynamicRow, ExecuteMigration, Migration, MigrationHistory,
    Poolable, TransactionCallback, TransactionOptions, Transactionable,
};

// -------------------- Shared Pools --------------------

impl<P: Poolable> Context for &P {
    type Target = P::Target;
    type Error = P::Error;

    const ADAPTER: Adapter = <P as Context>::ADAPTER;
}

impl<P: Poolable<Connection: Driver>> Driver for &P {
    async fn fetch(&mut self, statement: Compiled<Self>) -> Result<Vec<DynamicRow>, Self::Error> {
        self.acquire().await?.fetch(statement).await
    }

    fn fetch_stream(
        &mut self,
        statement: Compiled<Self>,
    ) -> impl Stream<Item = Result<DynamicRow, Self::Error>> + Send {
        stream! {
            match self.acquire().await {
                Ok(mut connection) => {
                    for await row in connection.fetch_stream(statement) {
                        yield row;
                    }
                }
                Err(error) => yield Err(error),
            }
        }
    }

    async fn run(&mut self, statement: Compiled<Self>) -> Result<u64, Self::Error> {
        self.acquire().await?.run(statement).await
    }
}

impl<P: Poolable<Connection: Transactionable>> Transactionable for &P {
    type Transaction = <P::Connection as Transactionable>::Transaction;

    // An `async fn` would not be known to be `Send` here.
    #[allow(clippy::manual_async_fn)]
    fn transaction_with<T, E, F>(
        &mut self,
        options: TransactionOptions,
        callback: F,
    ) -> impl Future<Output = Result<T, E>> + Send
    where
        T: Send,
        E: From<Self::Error> + Send,
        F: for<'a> AsyncFnOnce(&'a mut Self::Transaction) -> Result<T, E>
            + TransactionCallback<Self::Transaction, T, E>,
    {
        async move {
            let mut connection = self.acquire().await?;

            connection.transaction_with(options, callback).await
        }
    }
}

/// The pool itself runs these, on a cheap clone, since it can close the
/// connection of a cancelled migration at once.
impl<P: Poolable + ExecuteMigration + Clone> ExecuteMigration for &P {
    async fn applied_migrations(
        &mut self,
        history: &MigrationHistory,
    ) -> Result<Vec<String>, Self::Error> {
        P::clone(self).applied_migrations(history).await
    }

    async fn apply_pending(
        &mut self,
        history: &MigrationHistory,
        migrations: &[Migration],
    ) -> Result<(), Self::Error> {
        P::clone(self).apply_pending(history, migrations).await
    }

    async fn rollback_migration(
        &mut self,
        history: &MigrationHistory,
        migration: &Migration,
    ) -> Result<(), Self::Error> {
        P::clone(self).rollback_migration(history, migration).await
    }
}
