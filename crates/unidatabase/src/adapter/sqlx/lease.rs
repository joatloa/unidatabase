//! How each SQLx executor provides the connection for one operation.

use std::{
    future::Future,
    ops::{Deref, DerefMut},
};

use sqlx::{Database, Pool, Transaction, pool::PoolConnection};

use crate::adapter::session::Discard;

// -------------------- Trait --------------------

/// Borrows or checks out a connection.
pub(crate) trait Lease<DB: Database>: Send {
    type Guard<'a>: DerefMut<Target = DB::Connection> + Discard + Send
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
    type Guard<'a> = Pooled<'a, DB>;

    async fn lease(&mut self) -> Result<Self::Guard<'_>, sqlx::Error> {
        Ok(Pooled(self))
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

// -------------------- Guards --------------------

impl<DB: Database> Discard for PoolConnection<DB> {
    fn discard(&mut self) {
        self.close_on_drop();
    }
}

/// A borrowed [`PoolConnection`] that can still be discarded.
pub(crate) struct Pooled<'a, DB: Database>(&'a mut PoolConnection<DB>);

impl<DB: Database> Deref for Pooled<'_, DB> {
    type Target = DB::Connection;

    fn deref(&self) -> &Self::Target {
        self.0
    }
}

impl<DB: Database> DerefMut for Pooled<'_, DB> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0
    }
}

impl<DB: Database> Discard for Pooled<'_, DB> {
    fn discard(&mut self) {
        self.0.discard();
    }
}
