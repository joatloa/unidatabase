use std::ops::AsyncFnOnce;

use async_trait::async_trait;

use crate::Executor;

/// Runs work inside a transaction. Implementations commit when the callback
/// returns `Ok` and roll back when it returns `Err`. The callback is an async
/// closure so it can borrow the transaction executor across `.await` points.
#[async_trait]
pub trait Transactional: Executor {
    type Transaction<'a>: Executor<Error = Self::Error> + Send
    where
        Self: 'a;

    async fn transaction<T: Send, F: Send>(&mut self, callback: F) -> Result<T, Self::Error>
    where
        F: for<'a> AsyncFnOnce(&'a mut Self::Transaction<'a>) -> Result<T, Self::Error>;
}
