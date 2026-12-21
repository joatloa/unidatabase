//! Shared Diesel Async execution contexts: connections, pools and transactions.

use async_trait::async_trait;
use diesel::query_builder::{QueryFragment, SqlQuery};
use diesel_async::pooled_connection::{
    PoolableConnection,
    deadpool::{Object, Pool},
};
use uniquery::node::{OperationNode, query::SelectQueryNode};

use crate::{
    DynamicRow, Poolable, Transactionable,
    adapters::common::{AdapterRunner, ExecOutcome},
    capabilities::RawExecutable,
    contexts::TransactionFuture,
};

use super::{error::DieselError, execution::DieselBackend};

#[async_trait]
impl<C: DieselBackend> AdapterRunner for C {
    type Error = DieselError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        self.search_query(node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        self.execute_query(node, want_insert_id).await
    }
}

#[async_trait]
impl<C> AdapterRunner for Object<C>
where
    C: DieselBackend + PoolableConnection + 'static,
    for<'a> diesel::dsl::select<diesel::dsl::AsExprOf<i32, diesel::sql_types::Integer>>:
        diesel_async::methods::LoadQuery<'a, C, i32>,
    SqlQuery: QueryFragment<C::Backend>,
{
    type Error = DieselError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        (&mut **self).search_query(node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        (&mut **self).execute_query(node, want_insert_id).await
    }
}

#[async_trait]
impl<C> AdapterRunner for Pool<C>
where
    C: DieselBackend + PoolableConnection + 'static,
    for<'a> diesel::dsl::select<diesel::dsl::AsExprOf<i32, diesel::sql_types::Integer>>:
        diesel_async::methods::LoadQuery<'a, C, i32>,
    SqlQuery: QueryFragment<C::Backend>,
{
    type Error = DieselError;

    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error> {
        let mut connection = self
            .get()
            .await
            .map_err(|error| DieselError::Pool(error.to_string()))?;
        connection.search_query(node).await
    }

    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error> {
        let mut connection = self
            .get()
            .await
            .map_err(|error| DieselError::Pool(error.to_string()))?;
        connection.execute_query(node, want_insert_id).await
    }
}

#[async_trait]
impl<C: DieselBackend> RawExecutable for C {
    type Error = DieselError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        self.raw_query(sql).await
    }
}

#[async_trait]
impl<C> RawExecutable for Object<C>
where
    C: DieselBackend + PoolableConnection + 'static,
    for<'a> diesel::dsl::select<diesel::dsl::AsExprOf<i32, diesel::sql_types::Integer>>:
        diesel_async::methods::LoadQuery<'a, C, i32>,
    SqlQuery: QueryFragment<C::Backend>,
{
    type Error = DieselError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        (&mut **self).raw_query(sql).await
    }
}

#[async_trait]
impl<C> RawExecutable for Pool<C>
where
    C: DieselBackend + PoolableConnection + 'static,
    for<'a> diesel::dsl::select<diesel::dsl::AsExprOf<i32, diesel::sql_types::Integer>>:
        diesel_async::methods::LoadQuery<'a, C, i32>,
    SqlQuery: QueryFragment<C::Backend>,
{
    type Error = DieselError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        let mut connection = self
            .get()
            .await
            .map_err(|error| DieselError::Pool(error.to_string()))?;
        connection.raw_query(sql).await
    }
}

#[async_trait]
impl<C> Poolable for Pool<C>
where
    C: DieselBackend + PoolableConnection + 'static,
    for<'a> diesel::dsl::select<diesel::dsl::AsExprOf<i32, diesel::sql_types::Integer>>:
        diesel_async::methods::LoadQuery<'a, C, i32>,
    SqlQuery: QueryFragment<C::Backend>,
{
    type Connection = Object<C>;
    type Error = DieselError;

    async fn acquire(&self) -> Result<Self::Connection, Self::Error> {
        self.get()
            .await
            .map_err(|error| DieselError::Pool(error.to_string()))
    }
}

#[async_trait]
impl<C> Transactionable for Pool<C>
where
    C: DieselBackend + PoolableConnection + 'static,
    i32: diesel::deserialize::FromSql<diesel::sql_types::Integer, C::Backend>,
    diesel::dsl::select<
        diesel::internal::derives::as_expression::Bound<diesel::sql_types::Integer, i32>,
    >: QueryFragment<
            C::Backend,
            <C::Backend as diesel::backend::SqlDialect>::SelectStatementSyntax,
        >,
    SqlQuery: QueryFragment<C::Backend>,
{
    type Error = DieselError;
    type Transaction = C;

    async fn transaction<T, F>(&mut self, callback: F) -> Result<T, Self::Error>
    where
        T: Send,
        F: Send
            + for<'a> FnOnce(&'a mut Self::Transaction) -> TransactionFuture<'a, T, Self::Error>,
    {
        let mut connection = self
            .get()
            .await
            .map_err(|error| DieselError::Pool(error.to_string()))?;
        (*connection)
            .transaction(async move |raw| callback(raw).await)
            .await
    }
}
