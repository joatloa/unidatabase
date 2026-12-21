//! Errors returned by the Diesel Async adapters.

use uniquery::compiler::CompileError;

use crate::{ErrorKind, adapters::shared::AdapterError};

/// Errors returned by the Diesel Async adapters.
#[derive(Debug, thiserror::Error)]
pub enum DieselError {
    /// The pool could not be built or a connection could not be acquired.
    #[error("Diesel pool error: {0}")]
    Pool(String),
    /// An error from Diesel while running or decoding a query.
    #[error("Diesel query error: {0}")]
    Query(#[from] diesel::result::Error),
    /// Uniquery could not compile the operation node into SQL.
    #[error("Uniquery compilation error: {0}")]
    Compile(#[from] CompileError),
    /// An operation, statement shape or value is not supported by this adapter.
    #[error("unsupported Diesel operation: {0}")]
    UnsupportedValue(String),
}

impl DieselError {
    /// Maps this error onto a backend-neutral [`ErrorKind`].
    ///
    /// # Examples
    ///
    /// ```
    /// use unidatabase::ErrorKind;
    /// use unidatabase::adapters::diesel::DieselError;
    ///
    /// assert_eq!(DieselError::Pool("closed".into()).kind(), ErrorKind::Connection);
    /// assert_eq!(
    ///     DieselError::UnsupportedValue("arrays".into()).kind(),
    ///     ErrorKind::Unsupported,
    /// );
    /// ```
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Pool(_) => ErrorKind::Connection,
            Self::Query(diesel::result::Error::DeserializationError(_)) => ErrorKind::Decode,
            Self::Query(diesel::result::Error::SerializationError(_)) => ErrorKind::Bind,
            Self::Query(_) => ErrorKind::Execute,
            Self::Compile(_) => ErrorKind::Compile,
            Self::UnsupportedValue(_) => ErrorKind::Unsupported,
        }
    }
}

impl AdapterError for DieselError {
    fn unsupported(message: impl Into<String>) -> Self {
        Self::UnsupportedValue(message.into())
    }
}
