//! Independent database operation capabilities.
//!
//! A backend implements only the operations it supports. These traits do not
//! inherit from a common executor trait: each implementation already has
//! access to the backend connection it needs.

use async_trait::async_trait;
use uniquery::node::query::{
    DeleteQueryNode, InsertQueryNode, MergeQueryNode, SelectQueryNode, UpdateQueryNode,
};
use uniquery::node::schema::{
    AlterTableNode, AlterTypeNode, CreateIndexNode, CreateSchemaNode, CreateTableNode,
    CreateTypeNode, CreateViewNode, DropIndexNode, DropSchemaNode, DropTableNode, DropTypeNode,
    DropViewNode, RefreshMaterializedViewNode,
};

use crate::{DatabaseRow, DeleteResult, InsertResult, MergeResult, UpdateResult};

// -------------------- Raw SQL --------------------

/// Executes an arbitrary SQL string, typically for backend-specific setup or
/// statements that are not represented by Uniquery operation nodes.
///
/// This capability is intentionally optional. Non-SQL backends need not
/// implement it.
#[async_trait]
pub trait RawExecutable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error>;
}

// -------------------- Queries --------------------

#[async_trait]
pub trait Searchable: Send {
    type Error: std::error::Error + Send + Sync + 'static;
    type Row: DatabaseRow + Send;

    async fn search(&mut self, node: SelectQueryNode) -> Result<Vec<Self::Row>, Self::Error>;
}

#[async_trait]
pub trait Insertable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn insert(&mut self, node: InsertQueryNode) -> Result<InsertResult, Self::Error>;
}

#[async_trait]
pub trait Updatable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn update(&mut self, node: UpdateQueryNode) -> Result<UpdateResult, Self::Error>;
}

#[async_trait]
pub trait Deletable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn delete(&mut self, node: DeleteQueryNode) -> Result<DeleteResult, Self::Error>;
}

#[async_trait]
pub trait Mergeable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn merge(&mut self, node: MergeQueryNode) -> Result<MergeResult, Self::Error>;
}

// -------------------- Tables --------------------

#[async_trait]
pub trait TableCreatable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn create_table(&mut self, node: CreateTableNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait TableDroppable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn drop_table(&mut self, node: DropTableNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait TableAlterable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn alter_table(&mut self, node: AlterTableNode) -> Result<(), Self::Error>;
}

// -------------------- Schemas --------------------

#[async_trait]
pub trait SchemaCreatable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn create_schema(&mut self, node: CreateSchemaNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait SchemaDroppable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn drop_schema(&mut self, node: DropSchemaNode) -> Result<(), Self::Error>;
}

// -------------------- Indexes --------------------

#[async_trait]
pub trait IndexCreatable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn create_index(&mut self, node: CreateIndexNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait IndexDroppable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn drop_index(&mut self, node: DropIndexNode) -> Result<(), Self::Error>;
}

// -------------------- Views --------------------

#[async_trait]
pub trait ViewCreatable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn create_view(&mut self, node: CreateViewNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait ViewDroppable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn drop_view(&mut self, node: DropViewNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait MaterializedViewRefreshable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn refresh_materialized_view(
        &mut self,
        node: RefreshMaterializedViewNode,
    ) -> Result<(), Self::Error>;
}

// -------------------- Types --------------------

#[async_trait]
pub trait TypeCreatable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn create_type(&mut self, node: CreateTypeNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait TypeDroppable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn drop_type(&mut self, node: DropTypeNode) -> Result<(), Self::Error>;
}

#[async_trait]
pub trait TypeAlterable: Send {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn alter_type(&mut self, node: AlterTypeNode) -> Result<(), Self::Error>;
}
