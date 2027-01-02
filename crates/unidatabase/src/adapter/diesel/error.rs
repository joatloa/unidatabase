//! The error type of the Diesel executors.

use crate::interface::{
    CompileError, ConstraintKind, DatabaseError, DecodeError, ErrorKind, MigrationError,
};

// -------------------- Error --------------------

/// Errors returned by the Diesel executors.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DieselError {
    /// An error reported by Diesel.
    #[error("Diesel error: {0}")]
    Diesel(#[from] diesel::result::Error),
    /// A connection could not be acquired from the pool.
    #[error("Diesel pool error: {0}")]
    Pool(String),
    /// A transaction failed and could not be rolled back. The database discards
    /// it once the connection closes.
    #[error("rollback failed: {0}")]
    Rollback(#[source] diesel::result::Error),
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

impl DatabaseError for DieselError {
    fn kind(&self) -> ErrorKind {
        use diesel::result::{DatabaseErrorKind, Error};

        match self {
            Self::Diesel(error) => match error {
                Error::DatabaseError(DatabaseErrorKind::ClosedConnection, _)
                | Error::BrokenTransactionManager => ErrorKind::Connection,
                Error::SerializationError(_) => ErrorKind::Bind,
                Error::DeserializationError(_) => ErrorKind::Decode,
                _ => ErrorKind::Execute,
            },
            Self::Pool(_) => ErrorKind::Connection,
            Self::Rollback(_) => ErrorKind::Connection,
            Self::Migration(_) => ErrorKind::Migration,
            Self::Compile(_) => ErrorKind::Compile,
            Self::Decode(_) => ErrorKind::Decode,
            Self::Bind(_) => ErrorKind::Bind,
            Self::Unsupported(_) => ErrorKind::Unsupported,
        }
    }

    fn constraint(&self) -> Option<ConstraintKind> {
        use diesel::result::{DatabaseErrorKind, Error};

        let Self::Diesel(Error::DatabaseError(kind, _)) = self else {
            return None;
        };

        match kind {
            DatabaseErrorKind::UniqueViolation => Some(ConstraintKind::Unique),
            DatabaseErrorKind::ForeignKeyViolation => Some(ConstraintKind::ForeignKey),
            DatabaseErrorKind::NotNullViolation => Some(ConstraintKind::NotNull),
            DatabaseErrorKind::CheckViolation => Some(ConstraintKind::Check),
            _ => None,
        }
    }
}
