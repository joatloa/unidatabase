//! Safety checks around Uniquery's compiler boundary.

use uniquery::node::{
    OperationNode,
    value::ValueNode,
    visitor::{OperationNodeVisitor, VisitControl, walk_node_at},
};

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

/// Reject Uniquery values explicitly marked for SQL literal interpolation.
/// Normal ValueNodes and primitive value lists are still parameterized by the
/// Uniquery compiler and bound by the adapter.
pub(crate) fn ensure_values_are_bound(node: &OperationNode) -> Result<(), &'static str> {
    let mut guard = ImmediateValueGuard::default();
    let _ = walk_node_at(&mut guard, node);
    if guard.found {
        Err("Uniquery ValueNode.immediate=true is not supported; use bound values")
    } else {
        Ok(())
    }
}
