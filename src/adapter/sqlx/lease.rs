//! How each SQLx executor provides the connection for one operation.

use std::{future::Future, ops::DerefMut};

use sqlx::{Database, Pool, Transaction, pool::PoolConnection};

// -------------------- Trait --------------------

/// Borrows or checks out a connection.
pub(crate) trait Lease<DB: Database>: Send {
    type Guard<'a>: DerefMut<Target = DB::Connection> + Send
    where
        Self: 'a;

    fn lease(&mut self) -> impl Future<Output = Result<Self::Guard<'_>, sqlx::Error>> + Send;
}

// -------------------- Implementations --------------------

impl<DB: Database> Lease<DB> for Pool<DB> {
    type Guard<'a> = PoolConnection<DB>;

    async fn lease(&mut self) -> Result<Self::Guard<'_>, sqlx::Error> {
        self.acquire().await
    }
}

impl<DB: Database> Lease<DB> for PoolConnection<DB> {
    type Guard<'a> = &'a mut DB::Connection;

    async fn lease(&mut self) -> Result<Self::Guard<'_>, sqlx::Error> {
        Ok(&mut **self)
    }
}

impl<DB: Database> Lease<DB> for Transaction<'_, DB> {
    type Guard<'a>
        = &'a mut DB::Connection
    where
        Self: 'a;

    async fn lease(&mut self) -> Result<Self::Guard<'_>, sqlx::Error> {
        Ok(&mut **self)
    }
}
