//! Shared capability plumbing macros for adapters.

/// Implements every supported query and schema capability for a type
/// implementing `AdapterRunner`.
///
/// The first argument is the full impl header token group, for example
/// `[impl]`, `[impl<'a>]` or `[impl<DB: SqlxBackend>]`. The public error type
/// is passed explicitly so the private `AdapterRunner` trait does not leak
/// into public capability interfaces.
macro_rules! impl_adapter_capabilities {
    ([$($impl:tt)*] $ty:ty, $error:ty) => {
        #[::async_trait::async_trait]
        $($impl)* $crate::capabilities::Searchable for $ty {
            type Error = $error;
            type Row = $crate::DynamicRow;

            async fn search(
                &mut self,
                node: ::uniquery::node::query::SelectQueryNode,
            ) -> Result<Vec<Self::Row>, Self::Error> {
                $crate::adapters::common::AdapterRunner::run_search(self, node).await
            }
        }

        #[::async_trait::async_trait]
        $($impl)* $crate::capabilities::Insertable for $ty {
            type Error = $error;

            async fn insert(
                &mut self,
                node: ::uniquery::node::query::InsertQueryNode,
            ) -> Result<$crate::InsertResult, Self::Error> {
                $crate::adapters::common::reject_returning::<Self::Error>(
                    node.returning.is_some(),
                )?;

                let out = $crate::adapters::common::AdapterRunner::run_execute(
                    self,
                    node.into(),
                    true,
                )
                .await?;

                Ok($crate::InsertResult {
                    rows_affected: out.rows_affected,
                    last_insert_id: out.last_insert_id,
                })
            }
        }

        #[::async_trait::async_trait]
        $($impl)* $crate::capabilities::Updatable for $ty {
            type Error = $error;

            async fn update(
                &mut self,
                node: ::uniquery::node::query::UpdateQueryNode,
            ) -> Result<$crate::UpdateResult, Self::Error> {
                $crate::adapters::common::reject_returning::<Self::Error>(
                    node.returning.is_some(),
                )?;

                let out = $crate::adapters::common::AdapterRunner::run_execute(
                    self,
                    node.into(),
                    false,
                )
                .await?;

                Ok($crate::UpdateResult {
                    rows_affected: out.rows_affected,
                })
            }
        }

        #[::async_trait::async_trait]
        $($impl)* $crate::capabilities::Deletable for $ty {
            type Error = $error;

            async fn delete(
                &mut self,
                node: ::uniquery::node::query::DeleteQueryNode,
            ) -> Result<$crate::DeleteResult, Self::Error> {
                $crate::adapters::common::reject_returning::<Self::Error>(
                    node.returning.is_some(),
                )?;

                let out = $crate::adapters::common::AdapterRunner::run_execute(
                    self,
                    node.into(),
                    false,
                )
                .await?;

                Ok($crate::DeleteResult {
                    rows_affected: out.rows_affected,
                })
            }
        }

        $crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, $error,
            TableCreatable,
            create_table,
            CreateTableNode
        );

        $crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, $error,
            TableDroppable,
            drop_table,
            DropTableNode
        );

        $crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, $error,
            TableAlterable,
            alter_table,
            AlterTableNode
        );

        $crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, $error,
            IndexCreatable,
            create_index,
            CreateIndexNode
        );

        $crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, $error,
            IndexDroppable,
            drop_index,
            DropIndexNode
        );

        $crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, $error,
            ViewCreatable,
            create_view,
            CreateViewNode
        );

        $crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, $error,
            ViewDroppable,
            drop_view,
            DropViewNode
        );
    };
}

/// Implements one schema capability trait by compiling the node and running
/// it through [`AdapterRunner::run_execute`](crate::adapters::common::AdapterRunner::run_execute),
/// discarding the outcome.
macro_rules! impl_schema_capability {
    (
        [$($impl:tt)*] $ty:ty, $error:ty,
        $trait:ident,
        $method:ident,
        $node:ident
    ) => {
        #[::async_trait::async_trait]
        $($impl)* $crate::capabilities::$trait for $ty {
            type Error = $error;

            async fn $method(
                &mut self,
                node: ::uniquery::node::schema::$node,
            ) -> Result<(), Self::Error> {
                $crate::adapters::common::AdapterRunner::run_execute(
                    self,
                    node.into(),
                    false,
                )
                .await?;

                Ok(())
            }
        }
    };
}

/// Adds schema capabilities shared by the PostgreSQL and MySQL adapters.
/// Backend-specific unsupported operations (for example PostgreSQL types) are
/// added separately by the corresponding backend module.
#[cfg(any(
    feature = "sqlx-postgres",
    feature = "sqlx-mysql",
    feature = "diesel-postgres",
    feature = "diesel-mysql"
))]
macro_rules! impl_server_schema_capabilities {
    ([$($impl:tt)*] $ty:ty, $error:ty) => {
        $crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, $error, SchemaCreatable, create_schema, CreateSchemaNode
        );
        $crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, $error, SchemaDroppable, drop_schema, DropSchemaNode
        );
    };
}

/// Implements the PostgreSQL `MERGE` capability on an execution context.
#[cfg(any(feature = "sqlx-postgres", feature = "diesel-postgres"))]
macro_rules! impl_mergeable_capability {
    ([$($impl:tt)*] $ty:ty, $error:ty) => {
        #[::async_trait::async_trait]
        $($impl)* $crate::capabilities::Mergeable for $ty {
            type Error = $error;

            async fn merge(
                &mut self,
                node: ::uniquery::node::query::MergeQueryNode,
            ) -> Result<$crate::MergeResult, Self::Error> {
                let out = $crate::adapters::common::AdapterRunner::run_execute(
                    self,
                    node.into(),
                    false,
                )
                .await?;

                Ok($crate::MergeResult {
                    rows_affected: out.rows_affected,
                })
            }
        }
    };
}

pub(crate) use impl_adapter_capabilities;
#[cfg(any(feature = "sqlx-postgres", feature = "diesel-postgres"))]
pub(crate) use impl_mergeable_capability;
pub(crate) use impl_schema_capability;
#[cfg(any(
    feature = "sqlx-postgres",
    feature = "sqlx-mysql",
    feature = "diesel-postgres",
    feature = "diesel-mysql"
))]
pub(crate) use impl_server_schema_capabilities;
