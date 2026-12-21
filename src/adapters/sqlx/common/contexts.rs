//! How each SQLx context provides a connection.

use async_trait::async_trait;
use sqlx::{Pool, Transaction, pool::PoolConnection};

use crate::{
    Poolable, Transactionable, adapters::common::ExecutionContext, contexts::TransactionFuture,
};

use super::{
    error::SqlxError,
    execution::{SqlxBackend, SqlxDriver},
};

#[async_trait]
impl<DB: SqlxBackend> ExecutionContext for PoolConnection<DB> {
    type Driver = SqlxDriver<DB>;
    type Lease<'a> = &'a mut DB::Connection;

    async fn lease(&mut self) -> Result<Self::Lease<'_>, SqlxError> {
        Ok(&mut **self)
    }
}

#[async_trait]
impl<DB: SqlxBackend> ExecutionContext for Transaction<'_, DB> {
    type Driver = SqlxDriver<DB>;
    type Lease<'a>
        = &'a mut DB::Connection
    where
        Self: 'a;

    async fn lease(&mut self) -> Result<Self::Lease<'_>, SqlxError> {
        Ok(&mut **self)
    }
}

#[async_trait]
impl<DB: SqlxBackend> ExecutionContext for Pool<DB> {
    type Driver = SqlxDriver<DB>;
    type Lease<'a> = PoolConnection<DB>;

    async fn lease(&mut self) -> Result<Self::Lease<'_>, SqlxError> {
        Poolable::acquire(self).await
    }
}

#[async_trait]
impl<DB: SqlxBackend> Poolable for Pool<DB> {
    type Connection = PoolConnection<DB>;
    type Error = SqlxError;

    async fn acquire(&self) -> Result<Self::Connection, Self::Error> {
        Ok(Pool::acquire(self).await?)
    }
}

#[async_trait]
impl<DB: SqlxBackend> Transactionable for Pool<DB> {
    type Error = SqlxError;
    type Transaction = Transaction<'static, DB>;

    async fn transaction<T, F>(&mut self, callback: F) -> Result<T, Self::Error>
    where
        T: Send,
        F: Send
            + for<'a> FnOnce(&'a mut Self::Transaction) -> TransactionFuture<'a, T, Self::Error>,
    {
        let mut transaction = Pool::begin(self).await?;

        match callback(&mut transaction).await {
            Ok(value) => {
                transaction.commit().await?;
                Ok(value)
            }
            Err(error) => {
                transaction.rollback().await?;
                Err(error)
            }
        }
    }
}
