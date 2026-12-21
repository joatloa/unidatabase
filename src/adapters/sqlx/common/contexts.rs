//! Shared SQLx execution contexts: connections, pooled connections and pools.

use async_trait::async_trait;
use sqlx::{Connection, Pool, Transaction, pool::PoolConnection};
use uniquery::node::{OperationNode, query::SelectQueryNode};

use crate::{
    Adapter, Backend, Dialect, DynamicRow, Poolable, Transactionable,
    adapters::common::{AdapterRunner, ExecOutcome},
    capabilities::{Migration, Migrationable, RawExecutable},
    contexts::TransactionFuture,
};

use super::{error::SqlxError, execution::SqlxBackend};

const MIGRATIONS_TABLE: &str = "__unidatabase_migrations";

async fn migration_ids_on<DB>(connection: &mut DB::Connection) -> Result<Vec<String>, SqlxError>
where
    DB: SqlxBackend,
{
    DB::raw_query(
        connection,
        &format!("CREATE TABLE IF NOT EXISTS {MIGRATIONS_TABLE} (id VARCHAR(255) PRIMARY KEY)"),
    )
    .await?;
    DB::migration_ids(connection).await
}

async fn migration_sql_on<DB>(
    connection: &mut DB::Connection,
    migration: &Migration,
    rollback: bool,
) -> Result<(), SqlxError>
where
    DB: SqlxBackend,
    DB::Connection: Connection<Database = DB>,
{
    let mut transaction = connection.begin().await?;
    let body = if rollback {
        migration.down.as_deref().unwrap_or("")
    } else {
        &migration.up
    };
    for statement in body.split(';').map(str::trim).filter(|sql| !sql.is_empty()) {
        DB::raw_query(&mut *transaction, statement).await?;
    }
    let id = migration.id.replace('\'', "''");
    let tracking = if rollback {
        format!("DELETE FROM {MIGRATIONS_TABLE} WHERE id = '{id}'")
    } else {
        format!("INSERT INTO {MIGRATIONS_TABLE} (id) VALUES ('{id}')")
    };
    DB::raw_query(&mut *transaction, &tracking).await?;
    transaction.commit().await?;
    Ok(())
}

// -------------------- Backend identity --------------------

impl<DB: SqlxBackend> Backend for Pool<DB> {
    const ADAPTER: Adapter = Adapter::Sqlx;
    const DIALECT: Dialect = DB::DIALECT;
}

impl<DB: SqlxBackend> Backend for PoolConnection<DB> {
    const ADAPTER: Adapter = Adapter::Sqlx;
    const DIALECT: Dialect = DB::DIALECT;
}

impl<DB: SqlxBackend> Backend for Transaction<'_, DB> {
    const ADAPTER: Adapter = Adapter::Sqlx;
    const DIALECT: Dialect = DB::DIALECT;
}

// -------------------- Pool connection: PoolConnection<DB> --------------------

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
impl<DB: SqlxBackend> RawExecutable for PoolConnection<DB> {
    type Error = SqlxError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        DB::raw_query(&mut **self, sql).await
    }
}

#[async_trait]
impl<DB> Migrationable for PoolConnection<DB>
where
    DB: SqlxBackend,
    DB::Connection: Connection<Database = DB>,
{
    type Error = SqlxError;

    async fn applied_migrations(&mut self) -> Result<Vec<String>, Self::Error> {
        migration_ids_on::<DB>(&mut **self).await
    }

    async fn apply_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        migration_ids_on::<DB>(&mut **self).await?;
        migration_sql_on::<DB>(&mut **self, migration, false).await
    }

    async fn rollback_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        if migration.down.is_none() {
            return Ok(());
        }
        migration_ids_on::<DB>(&mut **self).await?;
        migration_sql_on::<DB>(&mut **self, migration, true).await
    }
}

// -------------------- Transaction: Transaction<'_, DB> --------------------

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
impl<DB: SqlxBackend> RawExecutable for Transaction<'_, DB> {
    type Error = SqlxError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        DB::raw_query(&mut **self, sql).await
    }
}

#[async_trait]
impl<DB> Migrationable for Transaction<'_, DB>
where
    DB: SqlxBackend,
    DB::Connection: Connection<Database = DB>,
{
    type Error = SqlxError;

    async fn applied_migrations(&mut self) -> Result<Vec<String>, Self::Error> {
        migration_ids_on::<DB>(&mut **self).await
    }

    async fn apply_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        migration_ids_on::<DB>(&mut **self).await?;
        migration_sql_on::<DB>(&mut **self, migration, false).await
    }

    async fn rollback_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        if migration.down.is_none() {
            return Ok(());
        }
        migration_ids_on::<DB>(&mut **self).await?;
        migration_sql_on::<DB>(&mut **self, migration, true).await
    }
}

// -------------------- Pool: Pool<DB> --------------------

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
impl<DB: SqlxBackend> RawExecutable for Pool<DB> {
    type Error = SqlxError;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        let mut connection = Pool::acquire(self).await?;
        DB::raw_query(&mut connection, sql).await
    }
}

#[async_trait]
impl<DB> Migrationable for Pool<DB>
where
    DB: SqlxBackend,
    DB::Connection: Connection<Database = DB>,
{
    type Error = SqlxError;

    async fn applied_migrations(&mut self) -> Result<Vec<String>, Self::Error> {
        let mut connection = Pool::acquire(self).await?;
        migration_ids_on::<DB>(&mut connection).await
    }

    async fn apply_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        let mut connection = Pool::acquire(self).await?;
        migration_ids_on::<DB>(&mut connection).await?;
        migration_sql_on::<DB>(&mut connection, migration, false).await
    }

    async fn rollback_migration(&mut self, migration: &Migration) -> Result<(), Self::Error> {
        if migration.down.is_none() {
            return Ok(());
        }
        let mut connection = Pool::acquire(self).await?;
        migration_ids_on::<DB>(&mut connection).await?;
        migration_sql_on::<DB>(&mut connection, migration, true).await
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
