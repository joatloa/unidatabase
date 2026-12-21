//! Capability registration shared by Diesel Async backends.

use super::{error::DieselError, execution::DieselBackend};

// -------------------- Raw connections --------------------

crate::adapters::common::impl_adapter_capabilities!(
    [impl<C: DieselBackend>] C,
    DieselError
);
