//! Outcomes of statements.

use crate::interface::DecodeError;

// -------------------- Results --------------------

/// Outcome of [`execute_insert`](crate::interface::ExecuteInsert::execute_insert).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InsertResult {
    /// Number of rows inserted.
    pub rows_affected: u64,
}

/// Outcome of [`execute_update`](crate::interface::ExecuteUpdate::execute_update).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UpdateResult {
    /// Number of rows updated.
    pub rows_affected: u64,
}

/// Outcome of [`execute_delete`](crate::interface::ExecuteDelete::execute_delete).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeleteResult {
    /// Number of rows deleted.
    pub rows_affected: u64,
}

/// Outcome of [`execute_merge`](crate::interface::ExecuteMerge::execute_merge).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MergeResult {
    /// Number of rows inserted, updated or deleted.
    pub rows_affected: u64,
}

// -------------------- Row Count Helpers --------------------

/// The only row of a result, for example that of
/// [`execute_insert_returning`](crate::interface::ExecuteInsert::execute_insert_returning).
///
/// # Errors
///
/// Fails if there is no row or more than one.
///
/// # Examples
///
/// ```
/// use unidatabase::exactly_one;
///
/// assert_eq!(exactly_one(vec!["Ada"])?, "Ada");
/// assert!(exactly_one(Vec::<&str>::new()).is_err());
/// # Ok::<(), unidatabase::DecodeError>(())
/// ```
pub fn exactly_one<R>(rows: Vec<R>) -> Result<R, DecodeError> {
    at_most_one(rows)?.ok_or_else(|| DecodeError::new("expected one row, found none"))
}

/// The row of a result that has one or none.
///
/// # Errors
///
/// Fails if there is more than one row.
///
/// # Examples
///
/// ```
/// use unidatabase::at_most_one;
///
/// assert_eq!(at_most_one(vec!["Ada"])?, Some("Ada"));
/// assert!(at_most_one(vec!["Ada", "Grace"]).is_err());
/// # Ok::<(), unidatabase::DecodeError>(())
/// ```
pub fn at_most_one<R>(mut rows: Vec<R>) -> Result<Option<R>, DecodeError> {
    match rows.len() {
        0 | 1 => Ok(rows.pop()),
        count => Err(DecodeError::new(format!(
            "expected at most one row, found {count}"
        ))),
    }
}
