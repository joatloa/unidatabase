//! Obtaining connections and running transactions.

use std::{future::Future, pin::Pin};

use crate::interface::Context;

/// An executor that hands out dedicated connections.
///
/// # Examples
///
/// ```
/// use unidatabase::{ExecuteSql, Poolable, SqlTarget};
///
/// async fn setup<P>(pool: &P) -> Result<u64, P::Error>
/// where
///     P: Poolable,
///     P::Target: SqlTarget,
///     P::Connection: ExecuteSql,
/// {
///     let mut connection = pool.acquire().await?;
///     connection.execute_sql("PRAGMA foreign_keys = ON").await
/// }
/// ```
pub trait Poolable: Context + Sync {
    /// The connection type handed out.
    type Connection: Context<Target = Self::Target, Error = Self::Error>;

    /// Waits for a connection. Dropping it returns it to the pool.
    fn acquire(&self) -> impl Future<Output = Result<Self::Connection, Self::Error>> + Send;
}

/// The boxed future returned by a transaction callback. Create it with
/// `Box::pin(async move { ... })`.
pub type TransactionFuture<'a, T, E> = Pin<Box<dyn Future<Output = Result<T, E>> + Send + 'a>>;

/// An executor that can run work atomically.
///
/// # Examples
///
/// ```
/// use unidatabase::{ExecuteSql, SqlTarget, Transactionable};
///
/// async fn seed<D>(db: &mut D) -> Result<u64, D::Error>
/// where
///     D: Transactionable,
///     D::Target: SqlTarget,
///     D::Transaction: ExecuteSql,
/// {
///     db.transaction(|tx| {
///         Box::pin(async move {
///             tx.execute_sql("INSERT INTO accounts (balance) VALUES (100)").await?;
///             tx.execute_sql("INSERT INTO accounts (balance) VALUES (200)").await
///         })
///     })
///     .await
/// }
/// ```
pub trait Transactionable: Context {
    /// The executor passed to the callback.
    type Transaction: Context<Target = Self::Target, Error = Self::Error>;

    /// Runs `callback` in a transaction, committing if it returns `Ok` and
    /// rolling back if it returns `Err`.
    ///
    /// # Errors
    ///
    /// Returns the callback's error, or the error from beginning or finishing
    /// the transaction.
    fn transaction<T, F>(
        &mut self,
        callback: F,
    ) -> impl Future<Output = Result<T, Self::Error>> + Send
    where
        T: Send,
        F: Send
            + for<'a> FnOnce(&'a mut Self::Transaction) -> TransactionFuture<'a, T, Self::Error>;
}
