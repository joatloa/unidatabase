//! The error type of the SQLx executors.

use crate::interface::{
    CompileError, ConstraintKind, DatabaseError, DecodeError, ErrorKind, MigrationError,
};

// -------------------- Error --------------------

/// Errors returned by the SQLx executors.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SqlxError {
    /// An error reported by SQLx.
    #[error("SQLx error: {0}")]
    Sqlx(#[from] sqlx::Error),
    /// A transaction failed and could not be rolled back. The database discards
    /// it once the connection closes.
    #[error("rollback failed: {0}")]
    Rollback(#[source] sqlx::Error),
    /// Migrations could not be applied.
    #[error(transparent)]
    Migration(#[from] MigrationError),
    /// An input could not be compiled.
    #[error(transparent)]
    Compile(#[from] CompileError),
    /// A row could not be converted into the requested type.
    #[error(transparent)]
    Decode(#[from] DecodeError),
    /// A parameter's text could not be parsed into its declared type.
    #[error("cannot bind parameter: {0}")]
    Bind(String),
    /// A value cannot be represented by this database or adapter.
    #[error("unsupported: {0}")]
    Unsupported(String),
}

// -------------------- Classification --------------------

impl DatabaseError for SqlxError {
    fn kind(&self) -> ErrorKind {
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
            Self::Rollback(_) => ErrorKind::Connection,
            Self::Migration(_) => ErrorKind::Migration,
            Self::Compile(_) => ErrorKind::Compile,
            Self::Decode(_) => ErrorKind::Decode,
            Self::Bind(_) => ErrorKind::Bind,
            Self::Unsupported(_) => ErrorKind::Unsupported,
        }
    }

    fn constraint(&self) -> Option<ConstraintKind> {
        let Self::Sqlx(sqlx::Error::Database(error)) = self else {
            return None;
        };
        match error.kind() {
            sqlx::error::ErrorKind::UniqueViolation => Some(ConstraintKind::Unique),
            sqlx::error::ErrorKind::ForeignKeyViolation => Some(ConstraintKind::ForeignKey),
            sqlx::error::ErrorKind::NotNullViolation => Some(ConstraintKind::NotNull),
            sqlx::error::ErrorKind::CheckViolation => Some(ConstraintKind::Check),
            _ => None,
        }
    }
}
