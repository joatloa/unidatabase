//! Errors returned by the SQLx adapters.

use uniquery::compiler::CompileError;

use crate::{ErrorKind, adapters::common::AdapterError};

/// Errors returned by the SQLx adapters.
#[derive(Debug, thiserror::Error)]
pub enum SqlxError {
    /// An error reported by SQLx while configuring, acquiring or using a
    /// connection.
    #[error("SQLx error: {0}")]
    Sqlx(#[from] sqlx::Error),
    /// Uniquery could not compile the operation node into SQL.
    #[error("Uniquery compilation error: {0}")]
    Compile(#[from] CompileError),
    /// An operation, statement shape or value is not supported by this adapter.
    #[error("unsupported SQLx operation: {0}")]
    UnsupportedValue(String),
}

impl SqlxError {
    /// Maps this error onto a backend-neutral [`ErrorKind`].
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Sqlx(error) => match error {
                sqlx::Error::Configuration(_)
                | sqlx::Error::Io(_)
                | sqlx::Error::Tls(_)
                | sqlx::Error::PoolTimedOut
                | sqlx::Error::PoolClosed
                | sqlx::Error::WorkerCrashed => ErrorKind::Connection,
                sqlx::Error::Encode(_) => ErrorKind::Bind,
                sqlx::Error::Decode(_)
                | sqlx::Error::ColumnDecode { .. }
                | sqlx::Error::ColumnNotFound(_)
                | sqlx::Error::ColumnIndexOutOfBounds { .. }
                | sqlx::Error::TypeNotFound { .. } => ErrorKind::Decode,
                _ => ErrorKind::Execute,
            },
            Self::Compile(_) => ErrorKind::Compile,
            Self::UnsupportedValue(_) => ErrorKind::Unsupported,
        }
    }
}

impl AdapterError for SqlxError {
    fn unsupported(message: impl Into<String>) -> Self {
        Self::UnsupportedValue(message.into())
    }
}
