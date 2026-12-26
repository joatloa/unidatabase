//! Outcomes of statements that do not return rows.

/// Outcome of [`execute_insert`](crate::interface::ExecuteInsert::execute_insert).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InsertResult {
    /// Number of rows inserted.
    pub rows_affected: u64,
    /// The generated row id, when the database reports one. PostgreSQL does
    /// not; use a `RETURNING` clause there.
    pub last_insert_id: Option<i64>,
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
