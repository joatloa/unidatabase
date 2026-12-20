use async_trait::async_trait;

use crate::Executor;

/// A connection pool. Concrete pool types also implement the operation
/// capabilities directly; each such implementation acquires a connection
/// internally for the duration of that operation.
#[async_trait]
pub trait Pool: Executor + Clone + Send + Sync {
    type Connection: Executor<Error = Self::Error>;

    async fn acquire(&self) -> Result<Self::Connection, Self::Error>;
}
