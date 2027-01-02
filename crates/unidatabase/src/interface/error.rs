//! Errors and their backend-neutral classification.

use std::fmt;

// -------------------- Error Kinds --------------------

/// The broad category of a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The connection or pool failed.
    Connection,
    /// An input could not be compiled.
    Compile,
    /// A parameter could not be bound.
    Bind,
    /// The database rejected or failed to run the statement.
    Execute,
    /// A result could not be decoded.
    Decode,
    /// The backend does not support the operation or value.
    Unsupported,
    /// Migrations are invalid or could not be applied.
    Migration,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

/// The kind of constraint a statement violated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConstraintKind {
    /// Primary key or unique.
    Unique,
    /// Foreign key.
    ForeignKey,
    /// `NOT NULL`.
    NotNull,
    /// `CHECK`.
    Check,
}

// -------------------- Database Error Trait --------------------

/// What every executor error offers to generic code.
///
/// An executor error must also convert from [`CompileError`] and
/// [`DecodeError`], see [`Context::Error`](crate::interface::Context::Error).
pub trait DatabaseError: std::error::Error + Send + Sync + 'static {
    /// The category of the failure.
    fn kind(&self) -> ErrorKind;

    /// The violated constraint, if the database reported one.
    fn constraint(&self) -> Option<ConstraintKind>;
}

// -------------------- Compile and Decode Errors --------------------

/// An input could not be turned into a statement.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("compilation failed: {message}")]
pub struct CompileError {
    message: String,
}

impl CompileError {
    /// Creates an error with a description of what could not be compiled.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// A result could not be converted into the requested type.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("decoding failed: {message}")]
pub struct DecodeError {
    message: String,
}

impl DecodeError {
    /// Creates an error with a description of the mismatch.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

// -------------------- Error --------------------

/// A ready-made executor error, for custom backends and for applications that
/// normalize errors from several backends.
///
/// # Examples
///
/// ```
/// use unidatabase::{CompileError, DatabaseError, Error, ErrorKind};
///
/// let error = Error::from(CompileError::new("empty identifier"));
/// assert_eq!(error.kind(), ErrorKind::Compile);
/// ```
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct Error {
    kind: ErrorKind,
    constraint: Option<ConstraintKind>,
    message: String,
}

impl Error {
    /// Creates an error from a category and a message.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            constraint: None,
            message: message.into(),
        }
    }

    /// Records the constraint that was violated.
    pub fn with_constraint(mut self, constraint: ConstraintKind) -> Self {
        self.constraint = Some(constraint);
        self
    }
}

impl DatabaseError for Error {
    fn kind(&self) -> ErrorKind {
        self.kind
    }

    fn constraint(&self) -> Option<ConstraintKind> {
        self.constraint
    }
}

// -------------------- Conversions --------------------

impl From<CompileError> for Error {
    fn from(error: CompileError) -> Self {
        Self::new(ErrorKind::Compile, error.to_string())
    }
}

impl From<DecodeError> for Error {
    fn from(error: DecodeError) -> Self {
        Self::new(ErrorKind::Decode, error.to_string())
    }
}
