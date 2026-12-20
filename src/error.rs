//! Backend-neutral error categories.
//!
//! Adapters keep their own detailed error types (for example
//! [`SqlxSqliteError`](crate::adapters::sqlx::SqlxSqliteError)) and expose a
//! `kind()` method returning an [`ErrorKind`], so applications can branch on
//! the category without matching on backend-specific variants.

use std::fmt;

/// Error categories shared by adapters.
///
/// # Examples
///
/// ```
/// use unidatabase::ErrorKind;
///
/// fn is_retryable(kind: ErrorKind) -> bool {
///     matches!(kind, ErrorKind::Connection)
/// }
///
/// assert!(is_retryable(ErrorKind::Connection));
/// assert!(!is_retryable(ErrorKind::Compile));
/// // `Display` prints the variant name.
/// assert_eq!(ErrorKind::Unsupported.to_string(), "Unsupported");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The connection or pool could not be configured, acquired or kept
    /// alive (I/O failures, pool timeouts, a closed pool).
    Connection,
    /// Uniquery failed to compile the operation node into SQL.
    Compile,
    /// A parameter could not be encoded or bound to the statement.
    Bind,
    /// The database rejected or failed to run the statement.
    Execute,
    /// A result row or column could not be decoded into a
    /// [`DatabaseValue`](crate::DatabaseValue).
    Decode,
    /// The operation, parameter or value type is not supported by this
    /// backend or adapter.
    Unsupported,
}

/// Optional backend-neutral error wrapper for applications that want to
/// normalize errors from multiple database adapters.
///
/// The wrapper carries an [`ErrorKind`] for programmatic handling and a
/// human-readable message. Its `Display` output is the message only.
///
/// # Examples
///
/// ```
/// use unidatabase::{Error, ErrorKind};
///
/// let error = Error::new(ErrorKind::Execute, "UNIQUE constraint failed: users.email");
///
/// assert_eq!(error.kind, ErrorKind::Execute);
/// assert_eq!(error.to_string(), "UNIQUE constraint failed: users.email");
/// ```
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct Error {
    /// The category of the failure.
    pub kind: ErrorKind,
    message: String,
}

impl Error {
    /// Creates an error from a category and a message.
    ///
    /// # Examples
    ///
    /// Normalizing an adapter-specific error, keeping its category and text:
    ///
    /// ```
    /// use unidatabase::{Error, ErrorKind};
    ///
    /// #[derive(Debug)]
    /// struct DriverError;
    /// impl std::fmt::Display for DriverError {
    ///     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    ///         write!(f, "disk I/O error")
    ///     }
    /// }
    ///
    /// let driver_error = DriverError;
    /// let normalized = Error::new(ErrorKind::Connection, driver_error.to_string());
    /// assert_eq!(normalized.kind, ErrorKind::Connection);
    /// assert_eq!(format!("{normalized}"), "disk I/O error");
    /// ```
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}
