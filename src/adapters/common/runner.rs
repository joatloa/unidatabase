//! Shared adapter runner abstraction and execution outcome.

use async_trait::async_trait;
use uniquery::node::{OperationNode, query::SelectQueryNode};

use crate::DynamicRow;

use super::error::AdapterError;

/// Result of running a non-query statement, before conversion into a public
/// result type.
pub(crate) struct ExecOutcome {
    /// Rows changed by the statement.
    pub rows_affected: u64,
    /// A generated insert identifier, when the backend exposes one.
    pub last_insert_id: Option<i64>,
}

/// Internal abstraction used to share capability implementations within a driver adapter.
#[async_trait]
pub(crate) trait AdapterRunner {
    type Error: AdapterError + std::error::Error + Send + Sync + 'static;

    /// Runs a `SELECT` and decodes every row.
    async fn run_search(&mut self, node: SelectQueryNode) -> Result<Vec<DynamicRow>, Self::Error>;

    /// Runs a statement that returns no rows.
    ///
    /// `want_insert_id` asks for a generated insert identifier (only meaningful for INSERT).
    async fn run_execute(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, Self::Error>;
}
