//! Every query and schema capability, implemented once for all adapters.
//!
//! Capabilities that only some databases support are bounded by a marker trait
//! on the context's driver, so they do not exist for other backends.

use async_trait::async_trait;
use uniquery::node::{
    OperationNode,
    query::{DeleteQueryNode, InsertQueryNode, MergeQueryNode, SelectQueryNode, UpdateQueryNode},
    schema::{
        AlterTableNode, AlterTypeNode, CreateIndexNode, CreateSchemaNode, CreateTableNode,
        CreateTypeNode, CreateViewNode, DropIndexNode, DropSchemaNode, DropTableNode, DropTypeNode,
        DropViewNode, RefreshMaterializedViewNode,
    },
};

use crate::{
    DeleteResult, DynamicRow, InsertResult, MergeResult, UpdateResult,
    capabilities::{
        Deletable, IndexCreatable, IndexDroppable, Insertable, MaterializedViewRefreshable,
        Mergeable, RawExecutable, SchemaCreatable, SchemaDroppable, Searchable, TableAlterable,
        TableCreatable, TableDroppable, TypeAlterable, TypeCreatable, TypeDroppable, Updatable,
        ViewCreatable, ViewDroppable,
    },
};

use super::{
    context::{
        ContextError, Driver, ExecOutcome, ExecutionContext, SupportsMaterializedViews,
        SupportsMerge, SupportsSchemas, SupportsTypes,
    },
    error::reject_returning,
};

/// Leases a connection and runs a non-query statement on it.
async fn run<T: ExecutionContext>(
    context: &mut T,
    node: impl Into<OperationNode> + Send,
    want_insert_id: bool,
) -> Result<ExecOutcome, ContextError<T>> {
    let node = node.into();
    let mut lease = context.lease().await?;
    <T::Driver>::execute(&mut *lease, node, want_insert_id).await
}

// -------------------- Queries --------------------

#[async_trait]
impl<T: ExecutionContext> RawExecutable for T {
    type Error = ContextError<T>;

    async fn execute_raw(&mut self, sql: &str) -> Result<u64, Self::Error> {
        let mut lease = self.lease().await?;
        <T::Driver>::execute_raw(&mut *lease, sql).await
    }
}

#[async_trait]
impl<T: ExecutionContext> Searchable for T {
    type Error = ContextError<T>;
    type Row = DynamicRow;

    async fn search(&mut self, node: SelectQueryNode) -> Result<Vec<Self::Row>, Self::Error> {
        let mut lease = self.lease().await?;
        <T::Driver>::search(&mut *lease, node).await
    }
}

#[async_trait]
impl<T: ExecutionContext> Insertable for T {
    type Error = ContextError<T>;

    async fn insert(&mut self, node: InsertQueryNode) -> Result<InsertResult, Self::Error> {
        reject_returning::<Self::Error>(node.returning.is_some())?;
        let out = run(self, node, true).await?;
        Ok(InsertResult {
            rows_affected: out.rows_affected,
            last_insert_id: out.last_insert_id,
        })
    }
}

#[async_trait]
impl<T: ExecutionContext> Updatable for T {
    type Error = ContextError<T>;

    async fn update(&mut self, node: UpdateQueryNode) -> Result<UpdateResult, Self::Error> {
        reject_returning::<Self::Error>(node.returning.is_some())?;
        let out = run(self, node, false).await?;
        Ok(UpdateResult {
            rows_affected: out.rows_affected,
        })
    }
}

#[async_trait]
impl<T: ExecutionContext> Deletable for T {
    type Error = ContextError<T>;

    async fn delete(&mut self, node: DeleteQueryNode) -> Result<DeleteResult, Self::Error> {
        reject_returning::<Self::Error>(node.returning.is_some())?;
        let out = run(self, node, false).await?;
        Ok(DeleteResult {
            rows_affected: out.rows_affected,
        })
    }
}

#[async_trait]
impl<T> Mergeable for T
where
    T: ExecutionContext,
    T::Driver: SupportsMerge,
{
    type Error = ContextError<T>;

    async fn merge(&mut self, node: MergeQueryNode) -> Result<MergeResult, Self::Error> {
        let out = run(self, node, false).await?;
        Ok(MergeResult {
            rows_affected: out.rows_affected,
        })
    }
}

// -------------------- Schema statements: all databases --------------------

#[async_trait]
impl<T: ExecutionContext> TableCreatable for T {
    type Error = ContextError<T>;

    async fn create_table(&mut self, node: CreateTableNode) -> Result<(), Self::Error> {
        run(self, node, false).await?;
        Ok(())
    }
}

#[async_trait]
impl<T: ExecutionContext> TableDroppable for T {
    type Error = ContextError<T>;

    async fn drop_table(&mut self, node: DropTableNode) -> Result<(), Self::Error> {
        run(self, node, false).await?;
        Ok(())
    }
}

#[async_trait]
impl<T: ExecutionContext> TableAlterable for T {
    type Error = ContextError<T>;

    async fn alter_table(&mut self, node: AlterTableNode) -> Result<(), Self::Error> {
        run(self, node, false).await?;
        Ok(())
    }
}

#[async_trait]
impl<T: ExecutionContext> IndexCreatable for T {
    type Error = ContextError<T>;

    async fn create_index(&mut self, node: CreateIndexNode) -> Result<(), Self::Error> {
        run(self, node, false).await?;
        Ok(())
    }
}

#[async_trait]
impl<T: ExecutionContext> IndexDroppable for T {
    type Error = ContextError<T>;

    async fn drop_index(&mut self, node: DropIndexNode) -> Result<(), Self::Error> {
        run(self, node, false).await?;
        Ok(())
    }
}

#[async_trait]
impl<T: ExecutionContext> ViewCreatable for T {
    type Error = ContextError<T>;

    async fn create_view(&mut self, node: CreateViewNode) -> Result<(), Self::Error> {
        run(self, node, false).await?;
        Ok(())
    }
}

#[async_trait]
impl<T: ExecutionContext> ViewDroppable for T {
    type Error = ContextError<T>;

    async fn drop_view(&mut self, node: DropViewNode) -> Result<(), Self::Error> {
        run(self, node, false).await?;
        Ok(())
    }
}

// -------------------- Schema statements: some databases --------------------

#[async_trait]
impl<T> SchemaCreatable for T
where
    T: ExecutionContext,
    T::Driver: SupportsSchemas,
{
    type Error = ContextError<T>;

    async fn create_schema(&mut self, node: CreateSchemaNode) -> Result<(), Self::Error> {
        run(self, node, false).await?;
        Ok(())
    }
}

#[async_trait]
impl<T> SchemaDroppable for T
where
    T: ExecutionContext,
    T::Driver: SupportsSchemas,
{
    type Error = ContextError<T>;

    async fn drop_schema(&mut self, node: DropSchemaNode) -> Result<(), Self::Error> {
        run(self, node, false).await?;
        Ok(())
    }
}

#[async_trait]
impl<T> TypeCreatable for T
where
    T: ExecutionContext,
    T::Driver: SupportsTypes,
{
    type Error = ContextError<T>;

    async fn create_type(&mut self, node: CreateTypeNode) -> Result<(), Self::Error> {
        run(self, node, false).await?;
        Ok(())
    }
}

#[async_trait]
impl<T> TypeDroppable for T
where
    T: ExecutionContext,
    T::Driver: SupportsTypes,
{
    type Error = ContextError<T>;

    async fn drop_type(&mut self, node: DropTypeNode) -> Result<(), Self::Error> {
        run(self, node, false).await?;
        Ok(())
    }
}

#[async_trait]
impl<T> TypeAlterable for T
where
    T: ExecutionContext,
    T::Driver: SupportsTypes,
{
    type Error = ContextError<T>;

    async fn alter_type(&mut self, node: AlterTypeNode) -> Result<(), Self::Error> {
        run(self, node, false).await?;
        Ok(())
    }
}

#[async_trait]
impl<T> MaterializedViewRefreshable for T
where
    T: ExecutionContext,
    T::Driver: SupportsMaterializedViews,
{
    type Error = ContextError<T>;

    async fn refresh_materialized_view(
        &mut self,
        node: RefreshMaterializedViewNode,
    ) -> Result<(), Self::Error> {
        run(self, node, false).await?;
        Ok(())
    }
}
