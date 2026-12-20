//! Traits for acquiring and managing execution contexts.

use std::pin::Pin;

use async_trait::async_trait;

// -------------------- Pool --------------------

/// Acquires a backend connection from a pool.
///
/// This trait deliberately makes no assumptions about the capabilities of the
/// returned connection. Consumers can express those requirements separately.
#[async_trait]
pub trait Poolable: Send + Sync {
    type Connection: Send;
    type Error: std::error::Error + Send + Sync + 'static;

    async fn acquire(&self) -> Result<Self::Connection, Self::Error>;
}

// -------------------- Transaction --------------------

pub type TransactionFuture<'a, T, E> = Pin<Box<dyn Future<Output = Result<T, E>> + Send + 'a>>;

/// Runs work inside a transaction.
///
/// The callback receives the backend's transaction execution context. The
/// implementation commits when the callback returns `Ok` and rolls back when
/// it returns `Err`.
#[async_trait]
pub trait Transactionable: Send {
    type Error: std::error::Error + Send + Sync + 'static;
    type Transaction: Send;

    async fn transaction<T, F>(&mut self, callback: F) -> Result<T, Self::Error>
    where
        T: Send,
        F: Send
            + for<'a> FnOnce(&'a mut Self::Transaction) -> TransactionFuture<'a, T, Self::Error>;
}
