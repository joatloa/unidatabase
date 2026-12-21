//! Shared SQL compilation for adapters.

use uniquery::{
    compiler::{CompiledQuery, SqlCompiler},
    node::{
        OperationNode,
        value::ValueNode,
        visitor::{OperationNodeVisitor, VisitControl, walk_node_at},
    },
};

use super::error::AdapterError;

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
