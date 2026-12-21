//! Traits for acquiring and managing execution contexts.
//!
//! An *execution context* is anything that can run operations: a pool, a
//! pooled connection or a transaction. [`Poolable`] turns a pool into a
//! connection, and [`Transactionable`] turns a connection or pool into a
//! transaction scope with automatic commit/rollback.

use std::pin::Pin;

use async_trait::async_trait;

use crate::Backend;

// -------------------- Pool --------------------

/// Acquires a backend connection from a pool.
///
/// The acquired connection should report the same adapter and dialect as the
/// pool. This trait deliberately makes no assumptions about the
/// capabilities of that connection; consumers express those requirements
/// separately.
///
/// # Examples
///
/// Acquire a connection from any pool, then require only the capability that
/// is needed:
///
/// ```
/// use unidatabase::{Poolable, capabilities::RawExecutable};
///
/// async fn run_setup<P>(pool: &P, sql: &str) -> Result<u64, P::Error>
/// where
///     P: Poolable,
///     P::Connection: RawExecutable<Error = P::Error>,
/// {
///     let mut connection = pool.acquire().await?;
///     connection.execute_raw(sql).await
/// }
/// ```
#[async_trait]
pub trait Poolable: Backend + Send + Sync {
    /// The connection type handed out by the pool.
    type Connection: Backend + Send;
    /// The error returned when a connection cannot be acquired.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Waits for and returns a connection from the pool.
    ///
    /// The connection is returned to the pool when dropped.
    async fn acquire(&self) -> Result<Self::Connection, Self::Error>;
}

// -------------------- Transaction --------------------

/// The boxed future a [`Transactionable::transaction`] callback must return.
///
/// It borrows the transaction for `'a`, so the future cannot outlive the
/// transaction scope. Build it with `Box::pin(async move { ... })`.
pub type TransactionFuture<'a, T, E> = Pin<Box<dyn Future<Output = Result<T, E>> + Send + 'a>>;

/// Runs work inside a transaction.
///
/// The callback receives a transaction context that reports the same adapter
/// and dialect as its parent. The implementation commits when the callback
/// returns `Ok` and rolls back when it returns `Err`.
///
/// # Examples
///
/// Two statements that succeed or fail together. If either statement
/// returns an error, the transaction is rolled back and nothing is kept:
///
/// ```
/// use unidatabase::{Transactionable, capabilities::RawExecutable};
///
/// async fn seed<D>(db: &mut D) -> Result<u64, D::Error>
/// where
///     D: Transactionable,
///     D::Transaction: RawExecutable<Error = D::Error>,
/// {
///     db.transaction(|tx| {
///         Box::pin(async move {
///             tx.execute_raw("INSERT INTO accounts (balance) VALUES (100)").await?;
///             tx.execute_raw("INSERT INTO accounts (balance) VALUES (200)").await
///         })
///     })
///     .await
/// }
/// ```
#[async_trait]
pub trait Transactionable: Backend + Send {
    /// The error type for starting, running, committing or rolling back.
    type Error: std::error::Error + Send + Sync + 'static;
    /// The execution context passed to the callback.
    type Transaction: Backend + Send;

    /// Begins a transaction, runs `callback` inside it and finishes it.
    ///
    /// Returns the callback's `Ok` value after a successful commit. If the
    /// callback returns `Err`, the transaction is rolled back and that error
    /// is returned. Errors from beginning or committing are also returned.
    async fn transaction<T, F>(&mut self, callback: F) -> Result<T, Self::Error>
    where
        T: Send,
        F: Send
            + for<'a> FnOnce(&'a mut Self::Transaction) -> TransactionFuture<'a, T, Self::Error>;
}
