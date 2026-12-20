use async_trait::async_trait;
use uniquery::node::query::{
    DeleteQueryNode, InsertQueryNode, MergeQueryNode, SelectQueryNode, UpdateQueryNode,
};

use crate::{DatabaseRow, DeleteResult, Executor, InsertResult, MergeResult, UpdateResult};

#[async_trait]
pub trait Searchable: Executor {
    type Row: DatabaseRow;
    async fn search(&mut self, node: SelectQueryNode) -> Result<Vec<Self::Row>, Self::Error>;
}

#[async_trait]
pub trait Insertable: Executor {
    async fn insert(&mut self, node: InsertQueryNode) -> Result<InsertResult, Self::Error>;
}

#[async_trait]
pub trait Updatable: Executor {
    async fn update(&mut self, node: UpdateQueryNode) -> Result<UpdateResult, Self::Error>;
}

#[async_trait]
pub trait Deletable: Executor {
    async fn delete(&mut self, node: DeleteQueryNode) -> Result<DeleteResult, Self::Error>;
}

#[async_trait]
pub trait Mergeable: Executor {
    async fn merge(&mut self, node: MergeQueryNode) -> Result<MergeResult, Self::Error>;
}
