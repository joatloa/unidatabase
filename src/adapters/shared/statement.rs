//! Turning an operation node into what a driver needs: SQL and bound
//! parameters.

use uniquery::{
    compiler::{CompiledQuery, SqlCompiler},
    node::{
        OperationNode,
        value::{SqlValue, ValueNode},
        visitor::{OperationNodeVisitor, VisitControl, walk_node_at},
    },
};

use super::error::AdapterError;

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
pub(crate) fn compile_dialect<D: SqlCompiler, E: AdapterError>(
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

    Ok(D::compile_query(&operation)?)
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
