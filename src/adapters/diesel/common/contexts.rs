//! How each Diesel Async context provides a connection.

use async_trait::async_trait;
use diesel::query_builder::{QueryFragment, SqlQuery};
use diesel_async::pooled_connection::{
    PoolableConnection,
    deadpool::{Object, Pool},
};

use crate::{
    Backend, Poolable, Transactionable, adapters::common::ExecutionContext,
    contexts::TransactionFuture,
};

use super::{
    error::DieselError,
    execution::{DieselBackend, DieselDriver},
};

// The `where` clauses below restate what `diesel-async` requires to pool a
// connection. Rust does not let a trait carry them implicitly.

type DieselSelect = diesel::dsl::select<
    diesel::internal::derives::as_expression::Bound<diesel::sql_types::Integer, i32>,
>;

// -------------------- Native connection --------------------

#[async_trait]
impl<C: DieselBackend> ExecutionContext for C {
    type Driver = DieselDriver<C>;
    type Lease<'a> = &'a mut C;

    async fn lease(&mut self) -> Result<Self::Lease<'_>, DieselError> {
        Ok(self)
    }
}

// -------------------- Pooled connection: Object<C> --------------------

#[async_trait]
impl<C> ExecutionContext for Object<C>
where
    C: DieselBackend + PoolableConnection + 'static,
    i32: diesel::deserialize::FromSql<diesel::sql_types::Integer, C::Backend>,
    DieselSelect: QueryFragment<
            C::Backend,
            <C::Backend as diesel::backend::SqlDialect>::SelectStatementSyntax,
        >,
    for<'a> diesel::dsl::select<diesel::dsl::AsExprOf<i32, diesel::sql_types::Integer>>:
        diesel_async::methods::LoadQuery<'a, C, i32>,
    SqlQuery: QueryFragment<C::Backend>,
{
    type Driver = DieselDriver<C>;
    type Lease<'a> = &'a mut C;

    async fn lease(&mut self) -> Result<Self::Lease<'_>, DieselError> {
        Ok(&mut **self)
    }
}

// -------------------- Pool: Pool<C> --------------------

#[async_trait]
impl<C> ExecutionContext for Pool<C>
where
    C: DieselBackend + PoolableConnection + 'static,
    i32: diesel::deserialize::FromSql<diesel::sql_types::Integer, C::Backend>,
    DieselSelect: QueryFragment<
            C::Backend,
            <C::Backend as diesel::backend::SqlDialect>::SelectStatementSyntax,
        >,
    for<'a> diesel::dsl::select<diesel::dsl::AsExprOf<i32, diesel::sql_types::Integer>>:
        diesel_async::methods::LoadQuery<'a, C, i32>,
    SqlQuery: QueryFragment<C::Backend>,
{
    type Driver = DieselDriver<C>;
    type Lease<'a> = Object<C>;

    async fn lease(&mut self) -> Result<Self::Lease<'_>, DieselError> {
        Poolable::acquire(self).await
    }
}

#[async_trait]
impl<C> Poolable for Pool<C>
where
    C: DieselBackend + PoolableConnection + 'static,
    i32: diesel::deserialize::FromSql<diesel::sql_types::Integer, C::Backend>,
    DieselSelect: QueryFragment<
            C::Backend,
            <C::Backend as diesel::backend::SqlDialect>::SelectStatementSyntax,
        >,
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
    C: DieselBackend + Backend + PoolableConnection + 'static,
    i32: diesel::deserialize::FromSql<diesel::sql_types::Integer, C::Backend>,
    DieselSelect: QueryFragment<
            C::Backend,
            <C::Backend as diesel::backend::SqlDialect>::SelectStatementSyntax,
        >,
    for<'a> diesel::dsl::select<diesel::dsl::AsExprOf<i32, diesel::sql_types::Integer>>:
        diesel_async::methods::LoadQuery<'a, C, i32>,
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
        let mut connection = Poolable::acquire(self).await?;

        (*connection)
            .transaction(async move |raw| callback(raw).await)
            .await
    }
}
