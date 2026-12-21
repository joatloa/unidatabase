//! Shared SQL compilation, parameter conversion and capability plumbing for adapters.

use async_trait::async_trait;
use uniquery::{
    compiler::{CompileError, CompiledQuery, SqlCompiler},
    node::{
        OperationNode,
        query::SelectQueryNode,
        value::{SqlValue, ValueNode},
        visitor::{OperationNodeVisitor, VisitControl, walk_node_at},
    },
};

use crate::DynamicRow;

// -------------------- Error plumbing --------------------

/// Implemented by adapter error types so shared code can build them.
pub(crate) trait AdapterError: From<CompileError> {
    fn unsupported(message: impl Into<String>) -> Self;
}

/// Fails with [`AdapterError::unsupported`] when a DML statement has a
/// `RETURNING` clause, because DML results are not exposed as dynamic rows
/// yet. Call it before running an insert, update or delete.
pub(crate) fn reject_returning<E: AdapterError>(has_returning: bool) -> Result<(), E> {
    if has_returning {
        Err(E::unsupported(
            "DML RETURNING is not yet exposed as dynamic result rows",
        ))
    } else {
        Ok(())
    }
}

// -------------------- Compilation --------------------

/// Visitor that records whether any value is marked `immediate`.
#[derive(Default)]
struct ImmediateValueGuard {
    found: bool,
}

impl OperationNodeVisitor for ImmediateValueGuard {
    fn visit_value(&mut self, node: &ValueNode) -> VisitControl {
        if node.immediate == Some(true) {
            self.found = true;
            VisitControl::Break
        } else {
            VisitControl::Continue
        }
    }
}

/// Compile an operation with the selected Uniquery SQL dialect.
pub(crate) fn compile_dialect<D: SqlCompiler + Default, E: AdapterError>(
    node: impl Into<OperationNode>,
) -> Result<CompiledQuery, E> {
    let operation = node.into();
    let mut guard = ImmediateValueGuard::default();
    let _ = walk_node_at(&mut guard, &operation);
    if guard.found {
        return Err(E::unsupported(
            "Uniquery ValueNode.immediate=true is not supported; use bound values",
        ));
    }
    let mut dialect = D::default();
    Ok(dialect.compile_query(&operation)?)
}

// -------------------- Parameters --------------------

/// A validated parameter ready for backend-specific binding. Adapters only map these to
/// their driver's bind call.
pub(crate) enum DatabaseParam {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    Bytes(Vec<u8>),
}

/// Validates compiled parameters and converts them to
/// [`DatabaseParam`]s.
///
/// Fails with an `unsupported` error for `i128` values outside the signed
/// 64-bit range and for array parameters, which are not supported by the current adapters.
pub(crate) fn database_params<E: AdapterError>(
    values: impl IntoIterator<Item = SqlValue>,
) -> Result<Vec<DatabaseParam>, E> {
    values
        .into_iter()
        .map(|value| {
            Ok(match value {
                SqlValue::Null => DatabaseParam::Null,
                SqlValue::Bool(v) => DatabaseParam::Bool(v),
                SqlValue::Int(v) => DatabaseParam::Int(v),
                SqlValue::Float(v) => DatabaseParam::Float(v),
                SqlValue::BigInt(v) => DatabaseParam::Int(i64::try_from(v).map_err(|_| {
                    E::unsupported("i128 values outside the signed 64-bit integer range")
                })?),
                SqlValue::String(v) => DatabaseParam::String(v),
                SqlValue::Bytes(v) => DatabaseParam::Bytes(v),
                SqlValue::Array(_) => {
                    return Err(E::unsupported(
                        "array parameters are not supported by this adapter",
                    ));
                }
            })
        })
        .collect()
}

// -------------------- Runner & capability macros --------------------

/// Result of running a non-query statement, before conversion into a public
/// result type.
pub(crate) struct ExecOutcome {
    /// Rows changed by the statement.
    pub rows_affected: u64,
    /// A generated insert identifier, when the backend exposes one.
    pub last_insert_id: Option<i64>,
}

/// Internal abstraction used to share capability implementations within a driver adapter.
#[async_trait]
pub(crate) trait AdapterRunner {
    type Error: AdapterError + std::error::Error + Send + Sync + 'static;

    /// Runs a `SELECT` and decodes every row.
    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error>;

    /// Runs a statement that returns no rows.
    ///
    /// `want_insert_id` asks for a generated insert identifier (only meaningful for INSERT).
    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error>;
}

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
/// it through [`AdapterRunner::run_execute`], discarding the outcome.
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
