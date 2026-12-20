use async_trait::async_trait;
use uniquery::node::query::{DeleteQueryNode, InsertQueryNode, SelectQueryNode, UpdateQueryNode};

use super::*;
use crate::capabilities::{Deletable, Insertable, Searchable, Updatable};

macro_rules! impl_sqlite_capabilities {
    ($type:ty) => {
        #[async_trait]
        impl Searchable for $type {
            type Row = DynamicRow;
            async fn search(
                &mut self,
                node: SelectQueryNode,
            ) -> Result<Vec<Self::Row>, Self::Error> {
                search_on(self.raw_connection(), node).await
            }
        }
        #[async_trait]
        impl Insertable for $type {
            async fn insert(&mut self, node: InsertQueryNode) -> Result<InsertResult, Self::Error> {
                if node.returning.is_some() {
                    return Err(SqlxSqliteError::UnsupportedValue(
                        "DML RETURNING is not yet exposed as dynamic result rows".into(),
                    ));
                }
                let result = execute_on(self.raw_connection(), node).await?;
                Ok(InsertResult {
                    rows_affected: result.rows_affected(),
                    last_insert_id: (result.rows_affected() > 0)
                        .then(|| result.last_insert_rowid()),
                })
            }
        }
        #[async_trait]
        impl Updatable for $type {
            async fn update(&mut self, node: UpdateQueryNode) -> Result<UpdateResult, Self::Error> {
                if node.returning.is_some() {
                    return Err(SqlxSqliteError::UnsupportedValue(
                        "DML RETURNING is not yet exposed as dynamic result rows".into(),
                    ));
                }
                let result = execute_on(self.raw_connection(), node).await?;
                Ok(UpdateResult {
                    rows_affected: result.rows_affected(),
                })
            }
        }
        #[async_trait]
        impl Deletable for $type {
            async fn delete(&mut self, node: DeleteQueryNode) -> Result<DeleteResult, Self::Error> {
                if node.returning.is_some() {
                    return Err(SqlxSqliteError::UnsupportedValue(
                        "DML RETURNING is not yet exposed as dynamic result rows".into(),
                    ));
                }
                let result = execute_on(self.raw_connection(), node).await?;
                Ok(DeleteResult {
                    rows_affected: result.rows_affected(),
                })
            }
        }
    };
}

impl_sqlite_capabilities!(SqlxSqliteConnection);
impl_sqlite_capabilities!(SqlxSqliteTransaction<'_>);

#[async_trait]
impl Searchable for SqlxSqlitePool {
    type Row = DynamicRow;
    async fn search(&mut self, node: SelectQueryNode) -> Result<Vec<Self::Row>, Self::Error> {
        let mut connection = self.pool.acquire().await?;
        search_on(&mut *connection, node).await
    }
}

#[async_trait]
impl Insertable for SqlxSqlitePool {
    async fn insert(&mut self, node: InsertQueryNode) -> Result<InsertResult, Self::Error> {
        if node.returning.is_some() {
            return Err(SqlxSqliteError::UnsupportedValue(
                "DML RETURNING is not yet exposed as dynamic result rows".into(),
            ));
        }
        let mut connection = self.pool.acquire().await?;
        let result = execute_on(&mut *connection, node).await?;
        Ok(InsertResult {
            rows_affected: result.rows_affected(),
            last_insert_id: (result.rows_affected() > 0).then(|| result.last_insert_rowid()),
        })
    }
}

#[async_trait]
impl Updatable for SqlxSqlitePool {
    async fn update(&mut self, node: UpdateQueryNode) -> Result<UpdateResult, Self::Error> {
        if node.returning.is_some() {
            return Err(SqlxSqliteError::UnsupportedValue(
                "DML RETURNING is not yet exposed as dynamic result rows".into(),
            ));
        }
        let mut connection = self.pool.acquire().await?;
        let result = execute_on(&mut *connection, node).await?;
        Ok(UpdateResult {
            rows_affected: result.rows_affected(),
        })
    }
}

#[async_trait]
impl Deletable for SqlxSqlitePool {
    async fn delete(&mut self, node: DeleteQueryNode) -> Result<DeleteResult, Self::Error> {
        if node.returning.is_some() {
            return Err(SqlxSqliteError::UnsupportedValue(
                "DML RETURNING is not yet exposed as dynamic result rows".into(),
            ));
        }
        let mut connection = self.pool.acquire().await?;
        let result = execute_on(&mut *connection, node).await?;
        Ok(DeleteResult {
            rows_affected: result.rows_affected(),
        })
    }
}
