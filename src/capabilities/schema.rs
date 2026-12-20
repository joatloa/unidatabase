use async_trait::async_trait;
use uniquery::node::schema::{
    AlterTableNode, AlterTypeNode, CreateIndexNode, CreateSchemaNode, CreateTableNode,
    CreateTypeNode, CreateViewNode, DropIndexNode, DropSchemaNode, DropTableNode, DropTypeNode,
    DropViewNode, RefreshMaterializedViewNode,
};

use crate::Executor;

// -------------------- Tables --------------------

#[async_trait]
pub trait TableCreatable: Executor {
    async fn create_table(&mut self, node: CreateTableNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait TableDroppable: Executor {
    async fn drop_table(&mut self, node: DropTableNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait TableAlterable: Executor {
    async fn alter_table(&mut self, node: AlterTableNode) -> Result<(), Self::Error>;
}

// -------------------- Schemas --------------------

#[async_trait]
pub trait SchemaCreatable: Executor {
    async fn create_schema(&mut self, node: CreateSchemaNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait SchemaDroppable: Executor {
    async fn drop_schema(&mut self, node: DropSchemaNode) -> Result<(), Self::Error>;
}

// -------------------- Indexes --------------------

#[async_trait]
pub trait IndexCreatable: Executor {
    async fn create_index(&mut self, node: CreateIndexNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait IndexDroppable: Executor {
    async fn drop_index(&mut self, node: DropIndexNode) -> Result<(), Self::Error>;
}

// -------------------- Views --------------------

#[async_trait]
pub trait ViewCreatable: Executor {
    async fn create_view(&mut self, node: CreateViewNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait ViewDroppable: Executor {
    async fn drop_view(&mut self, node: DropViewNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait MaterializedViewRefreshable: Executor {
    async fn refresh_materialized_view(
        &mut self,
        node: RefreshMaterializedViewNode,
    ) -> Result<(), Self::Error>;
}

// -------------------- Types --------------------

#[async_trait]
pub trait TypeCreatable: Executor {
    async fn create_type(&mut self, node: CreateTypeNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait TypeDroppable: Executor {
    async fn drop_type(&mut self, node: DropTypeNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait TypeAlterable: Executor {
    async fn alter_type(&mut self, node: AlterTypeNode) -> Result<(), Self::Error>;
}
