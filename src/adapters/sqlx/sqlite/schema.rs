use super::*;
use crate::capabilities::{
    IndexCreatable, IndexDroppable, TableAlterable, TableCreatable, TableDroppable, ViewCreatable,
    ViewDroppable,
};
use uniquery::node::schema::{
    AlterTableNode, CreateIndexNode, CreateTableNode, CreateViewNode, DropIndexNode, DropTableNode,
    DropViewNode,
};

// -------------------- Table Capabilities --------------------

#[async_trait]
impl TableCreatable for SqlxSqlitePool {
    async fn create_table(&mut self, node: CreateTableNode) -> Result<(), Self::Error> {
        let mut connection = self.pool.acquire().await?;
        execute_on(&mut *connection, node).await?;
        Ok(())
    }
}

#[async_trait]
impl TableDroppable for SqlxSqlitePool {
    async fn drop_table(&mut self, node: DropTableNode) -> Result<(), Self::Error> {
        let mut connection = self.pool.acquire().await?;
        execute_on(&mut *connection, node).await?;
        Ok(())
    }
}

#[async_trait]
impl TableAlterable for SqlxSqlitePool {
    async fn alter_table(&mut self, node: AlterTableNode) -> Result<(), Self::Error> {
        let mut connection = self.pool.acquire().await?;
        execute_on(&mut *connection, node).await?;
        Ok(())
    }
}

// -------------------- Index Capabilities --------------------

#[async_trait]
impl IndexCreatable for SqlxSqlitePool {
    async fn create_index(&mut self, node: CreateIndexNode) -> Result<(), Self::Error> {
        let mut connection = self.pool.acquire().await?;
        execute_on(&mut *connection, node).await?;
        Ok(())
    }
}

#[async_trait]
impl IndexDroppable for SqlxSqlitePool {
    async fn drop_index(&mut self, node: DropIndexNode) -> Result<(), Self::Error> {
        let mut connection = self.pool.acquire().await?;
        execute_on(&mut *connection, node).await?;
        Ok(())
    }
}

// -------------------- View Capabilities --------------------

#[async_trait]
impl ViewCreatable for SqlxSqlitePool {
    async fn create_view(&mut self, node: CreateViewNode) -> Result<(), Self::Error> {
        let mut connection = self.pool.acquire().await?;
        execute_on(&mut *connection, node).await?;
        Ok(())
    }
}

#[async_trait]
impl ViewDroppable for SqlxSqlitePool {
    async fn drop_view(&mut self, node: DropViewNode) -> Result<(), Self::Error> {
        let mut connection = self.pool.acquire().await?;
        execute_on(&mut *connection, node).await?;
        Ok(())
    }
}

// -------------------- Connection & Transaction Capabilities --------------------

macro_rules! impl_sqlite_schema_capabilities {
    ($type:ty) => {
        // ---------- Table Capabilities

        #[async_trait]
        impl TableCreatable for $type {
            async fn create_table(&mut self, node: CreateTableNode) -> Result<(), Self::Error> {
                execute_on(self.raw_connection(), node).await?;
                Ok(())
            }
        }

        #[async_trait]
        impl TableDroppable for $type {
            async fn drop_table(&mut self, node: DropTableNode) -> Result<(), Self::Error> {
                execute_on(self.raw_connection(), node).await?;
                Ok(())
            }
        }

        #[async_trait]
        impl TableAlterable for $type {
            async fn alter_table(&mut self, node: AlterTableNode) -> Result<(), Self::Error> {
                execute_on(self.raw_connection(), node).await?;
                Ok(())
            }
        }

        // ---------- Index Capabilities

        #[async_trait]
        impl IndexCreatable for $type {
            async fn create_index(&mut self, node: CreateIndexNode) -> Result<(), Self::Error> {
                execute_on(self.raw_connection(), node).await?;
                Ok(())
            }
        }

        #[async_trait]
        impl IndexDroppable for $type {
            async fn drop_index(&mut self, node: DropIndexNode) -> Result<(), Self::Error> {
                execute_on(self.raw_connection(), node).await?;
                Ok(())
            }
        }

        // ---------- View Capabilities

        #[async_trait]
        impl ViewCreatable for $type {
            async fn create_view(&mut self, node: CreateViewNode) -> Result<(), Self::Error> {
                execute_on(self.raw_connection(), node).await?;
                Ok(())
            }
        }

        #[async_trait]
        impl ViewDroppable for $type {
            async fn drop_view(&mut self, node: DropViewNode) -> Result<(), Self::Error> {
                execute_on(self.raw_connection(), node).await?;
                Ok(())
            }
        }
    };
}

impl_sqlite_schema_capabilities!(SqlxSqliteConnection);
impl_sqlite_schema_capabilities!(SqlxSqliteTransaction<'_>);
