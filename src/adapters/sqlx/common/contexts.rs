//! Shared SQLx execution contexts: pools, connections and transactions.

use async_trait::async_trait;
use sqlx::{Pool, Transaction, pool::PoolConnection};
use uniquery::node::{OperationNode, query::SelectQueryNode};

use crate::{
    DynamicRow, Poolable, Transactionable,
    adapters::common::{AdapterRunner, ExecOutcome},
    capabilities::RawExecutable,
    contexts::TransactionFuture,
};

use super::{error::SqlxError, execution::SqlxBackend};

#[async_trait]
impl<DB: SqlxBackend> AdapterRunner for Pool<DB> {
    type Error = SqlxError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        let mut connection = Pool::acquire(self).await?;
        DB::search_query(&mut connection, node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        let mut connection = Pool::acquire(self).await?;
        DB::execute_query(&mut connection, node, want_insert_id).await
    }
}

#[async_trait]
impl<DB: SqlxBackend> AdapterRunner for PoolConnection<DB> {
    type Error = SqlxError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        DB::search_query(&mut **self, node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        DB::execute_query(&mut **self, node, want_insert_id).await
    }
}

#[async_trait]
impl<DB: SqlxBackend> AdapterRunner for Transaction<'_, DB> {
    type Error = SqlxError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        DB::search_query(&mut **self, node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        DB::execute_query(&mut **self, node, want_insert_id).await
    }
}

#[async_trait]
impl<DB: SqlxBackend> RawExecutable for Pool<DB> {
    type Error = SqlxError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        let mut connection = Pool::acquire(self).await?;
        DB::raw_query(&mut connection, sql).await
    }
}

#[async_trait]
impl<DB: SqlxBackend> RawExecutable for PoolConnection<DB> {
    type Error = SqlxError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        DB::raw_query(&mut **self, sql).await
    }
}

#[async_trait]
impl<DB: SqlxBackend> RawExecutable for Transaction<'_, DB> {
    type Error = SqlxError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        DB::raw_query(&mut **self, sql).await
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
