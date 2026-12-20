use async_trait::async_trait;
use uniquery::node::schema::{
    AlterTableNode, CreateIndexNode, CreateTableNode, CreateViewNode, DropIndexNode, DropTableNode,
    DropViewNode,
};

use super::*;
use crate::capabilities::{
    IndexCreatable, IndexDroppable, TableAlterable, TableCreatable, TableDroppable, ViewCreatable,
    ViewDroppable,
};

// -------------------- Connection Capabilities --------------------

#[async_trait]
impl TableCreatable for DieselSqliteConnection {
    async fn create_table(&mut self, node: CreateTableNode) -> Result<(), Self::Error> {
        execute_on(&mut *self.connection, node).await?;
        Ok(())
    }
}

#[async_trait]
impl TableDroppable for DieselSqliteConnection {
    async fn drop_table(&mut self, node: DropTableNode) -> Result<(), Self::Error> {
        execute_on(&mut *self.connection, node).await?;
        Ok(())
    }
}

#[async_trait]
impl TableAlterable for DieselSqliteConnection {
    async fn alter_table(&mut self, node: AlterTableNode) -> Result<(), Self::Error> {
        execute_on(&mut *self.connection, node).await?;
        Ok(())
    }
}

#[async_trait]
impl IndexCreatable for DieselSqliteConnection {
    async fn create_index(&mut self, node: CreateIndexNode) -> Result<(), Self::Error> {
        execute_on(&mut *self.connection, node).await?;
        Ok(())
    }
}

#[async_trait]
impl IndexDroppable for DieselSqliteConnection {
    async fn drop_index(&mut self, node: DropIndexNode) -> Result<(), Self::Error> {
        execute_on(&mut *self.connection, node).await?;
        Ok(())
    }
}

#[async_trait]
impl ViewCreatable for DieselSqliteConnection {
    async fn create_view(&mut self, node: CreateViewNode) -> Result<(), Self::Error> {
        execute_on(&mut *self.connection, node).await?;
        Ok(())
    }
}

#[async_trait]
impl ViewDroppable for DieselSqliteConnection {
    async fn drop_view(&mut self, node: DropViewNode) -> Result<(), Self::Error> {
        execute_on(&mut *self.connection, node).await?;
        Ok(())
    }
}

// -------------------- Pool Capabilities --------------------

#[async_trait]
impl TableCreatable for DieselSqlitePool {
    async fn create_table(&mut self, node: CreateTableNode) -> Result<(), Self::Error> {
        self.acquire().await?.create_table(node).await
    }
}

#[async_trait]
impl TableDroppable for DieselSqlitePool {
    async fn drop_table(&mut self, node: DropTableNode) -> Result<(), Self::Error> {
        self.acquire().await?.drop_table(node).await
    }
}

#[async_trait]
impl TableAlterable for DieselSqlitePool {
    async fn alter_table(&mut self, node: AlterTableNode) -> Result<(), Self::Error> {
        self.acquire().await?.alter_table(node).await
    }
}

#[async_trait]
impl IndexCreatable for DieselSqlitePool {
    async fn create_index(&mut self, node: CreateIndexNode) -> Result<(), Self::Error> {
        self.acquire().await?.create_index(node).await
    }
}

#[async_trait]
impl IndexDroppable for DieselSqlitePool {
    async fn drop_index(&mut self, node: DropIndexNode) -> Result<(), Self::Error> {
        self.acquire().await?.drop_index(node).await
    }
}

#[async_trait]
impl ViewCreatable for DieselSqlitePool {
    async fn create_view(&mut self, node: CreateViewNode) -> Result<(), Self::Error> {
        self.acquire().await?.create_view(node).await
    }
}

#[async_trait]
impl ViewDroppable for DieselSqlitePool {
    async fn drop_view(&mut self, node: DropViewNode) -> Result<(), Self::Error> {
        self.acquire().await?.drop_view(node).await
    }
}

// -------------------- Raw Connection Capabilities --------------------

#[async_trait]
impl TableCreatable for DieselSqliteRawConnection {
    async fn create_table(&mut self, node: CreateTableNode) -> Result<(), Self::Error> {
        execute_on(self, node).await?;
        Ok(())
    }
}

#[async_trait]
impl TableDroppable for DieselSqliteRawConnection {
    async fn drop_table(&mut self, node: DropTableNode) -> Result<(), Self::Error> {
        execute_on(self, node).await?;
        Ok(())
    }
}

#[async_trait]
impl TableAlterable for DieselSqliteRawConnection {
    async fn alter_table(&mut self, node: AlterTableNode) -> Result<(), Self::Error> {
        execute_on(self, node).await?;
        Ok(())
    }
}

#[async_trait]
impl IndexCreatable for DieselSqliteRawConnection {
    async fn create_index(&mut self, node: CreateIndexNode) -> Result<(), Self::Error> {
        execute_on(self, node).await?;
        Ok(())
    }
}

#[async_trait]
impl IndexDroppable for DieselSqliteRawConnection {
    async fn drop_index(&mut self, node: DropIndexNode) -> Result<(), Self::Error> {
        execute_on(self, node).await?;
        Ok(())
    }
}

#[async_trait]
impl ViewCreatable for DieselSqliteRawConnection {
    async fn create_view(&mut self, node: CreateViewNode) -> Result<(), Self::Error> {
        execute_on(self, node).await?;
        Ok(())
    }
}

#[async_trait]
impl ViewDroppable for DieselSqliteRawConnection {
    async fn drop_view(&mut self, node: DropViewNode) -> Result<(), Self::Error> {
        execute_on(self, node).await?;
        Ok(())
    }
}
