//! Shared Diesel Async execution contexts: connections, pooled connections and pools.

use async_trait::async_trait;
use diesel::query_builder::{QueryFragment, SqlQuery};
use diesel_async::pooled_connection::{
    PoolableConnection,
    deadpool::{Object, Pool},
};
use uniquery::node::{OperationNode, query::SelectQueryNode};

use crate::{
    Adapter, Backend, Dialect, DynamicRow, Poolable, Transactionable,
    adapters::common::{AdapterRunner, ExecOutcome},
    capabilities::{Migration, Migrationable, RawExecutable},
    contexts::TransactionFuture,
};

use super::{error::DieselError, execution::DieselBackend};

// -------------------- Shared pooled-connection bounds --------------------

type DieselSelect = diesel::dsl::select<
    diesel::internal::derives::as_expression::Bound<diesel::sql_types::Integer, i32>,
>;

async fn migration_ids_on<C: DieselBackend>(
    connection: &mut C,
) -> Result<Vec<String>, DieselError> {
    connection
        .raw_query(
            "CREATE TABLE IF NOT EXISTS __unidatabase_migrations (id VARCHAR(255) PRIMARY KEY)",
        )
        .await?;
    connection.migration_ids().await
}

async fn run_migration_on<C: DieselBackend>(
    connection: &mut C,
    migration: &Migration,
    rollback: bool,
) -> Result<(), DieselError> {
    let body = if rollback {
        migration.down.as_deref().unwrap_or("")
    } else {
        &migration.up
    };
    let id = migration.id.replace('\'', "''");
    let tracking = if rollback {
        format!("DELETE FROM __unidatabase_migrations WHERE id = '{id}'")
    } else {
        format!("INSERT INTO __unidatabase_migrations (id) VALUES ('{id}')")
    };
    connection
        .transaction::<_, DieselError, _>(async |transaction| {
            diesel_async::SimpleAsyncConnection::batch_execute(transaction, body).await?;
            transaction.raw_query(&tracking).await?;
            Ok(())
        })
        .await
}

// -------------------- Native connection --------------------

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
impl<C: DieselBackend> RawExecutable for C {
    type Error = DieselError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        self.raw_query(sql).await
    }
}

#[async_trait]
impl<C: DieselBackend> Migrationable for C {
    type Error = DieselError;

    async fn applied_migrations(&mut self) -> Result<Vec<String>, Self::Error> {
        migration_ids_on(self).await
    }

    async fn apply_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        migration_ids_on(self).await?;
        run_migration_on(self, migration, false).await
    }

    async fn rollback_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        if migration.down.is_none() {
            return Ok(());
        }
        migration_ids_on(self).await?;
        run_migration_on(self, migration, true).await
    }
}

// -------------------- Pooled connection: Object<C> --------------------

impl<C> Backend for Object<C>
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
    const ADAPTER: Adapter = Adapter::Diesel;
    const DIALECT: Dialect = C::DIALECT;
}

#[async_trait]
impl<C> AdapterRunner for Object<C>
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
impl<C> RawExecutable for Object<C>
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
    type Error = DieselError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        (&mut **self).raw_query(sql).await
    }
}

#[async_trait]
impl<C> Migrationable for Object<C>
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
    type Error = DieselError;

    async fn applied_migrations(&mut self) -> Result<Vec<String>, Self::Error> {
        migration_ids_on(&mut **self).await
    }

    async fn apply_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        migration_ids_on(&mut **self).await?;
        run_migration_on(&mut **self, migration, false).await
    }

    async fn rollback_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        if migration.down.is_none() {
            return Ok(());
        }
        migration_ids_on(&mut **self).await?;
        run_migration_on(&mut **self, migration, true).await
    }
}

// -------------------- Pool: Pool<C> --------------------

impl<C> Backend for Pool<C>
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
    const ADAPTER: Adapter = Adapter::Diesel;
    const DIALECT: Dialect = C::DIALECT;
}

#[async_trait]
impl<C> AdapterRunner for Pool<C>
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
impl<C> RawExecutable for Pool<C>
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
impl<C> Migrationable for Pool<C>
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
    type Error = DieselError;

    async fn applied_migrations(&mut self) -> Result<Vec<String>, Self::Error> {
        let mut connection = self
            .get()
            .await
            .map_err(|error| DieselError::Pool(error.to_string()))?;
        migration_ids_on(&mut *connection).await
    }

    async fn apply_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        let mut connection = self
            .get()
            .await
            .map_err(|error| DieselError::Pool(error.to_string()))?;
        migration_ids_on(&mut *connection).await?;
        run_migration_on(&mut *connection, migration, false).await
    }

    async fn rollback_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        if migration.down.is_none() {
            return Ok(());
        }
        let mut connection = self
            .get()
            .await
            .map_err(|error| DieselError::Pool(error.to_string()))?;
        migration_ids_on(&mut *connection).await?;
        run_migration_on(&mut *connection, migration, true).await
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
        let mut connection = self
            .get()
            .await
            .map_err(|error| DieselError::Pool(error.to_string()))?;

        (*connection)
            .transaction(async move |raw| callback(raw).await)
            .await
    }
}
