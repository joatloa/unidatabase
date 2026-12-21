//! Capability registration shared by SQLx backends.

use super::{error::SqlxError, execution::SqlxBackend};

// -------------------- Shared capabilities --------------------

crate::adapters::common::impl_adapter_capabilities!(
    [impl<DB: SqlxBackend>] ::sqlx::Pool<DB>,
    SqlxError
);
crate::adapters::common::impl_adapter_capabilities!(
    [impl<DB: SqlxBackend>] ::sqlx::pool::PoolConnection<DB>,
    SqlxError
);
crate::adapters::common::impl_adapter_capabilities!(
    [impl<'a, DB: SqlxBackend>] ::sqlx::Transaction<'a, DB>,
    SqlxError
);
