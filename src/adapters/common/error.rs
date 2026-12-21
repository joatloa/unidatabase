//! Shared adapter error plumbing.

use uniquery::compiler::CompileError;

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
