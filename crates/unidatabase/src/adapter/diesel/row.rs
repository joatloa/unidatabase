//! A result row on its way from Diesel to a [`DynamicRow`].
//!
//! Each database module implements `QueryableByName` for [`RawRow`], which is
//! how Diesel hands over columns whose types are not known in advance.

use std::{cell::RefCell, sync::Arc};

use super::DieselError;
use crate::adapter::columns::Columns;
use crate::interface::{ColumnInfo, DynamicRow, Value};

// -------------------- Row --------------------

thread_local! {
    /// The columns of the last row decoded on this thread.
    ///
    /// Diesel builds each row on its own, so this is how one row can reuse the
    /// metadata of another. A row only reuses columns that equal its own.
    static PREVIOUS: RefCell<Option<Arc<[ColumnInfo]>>> = const { RefCell::new(None) };
}

/// The decoded columns of one row.
pub(crate) struct RawRow {
    columns: Columns,
    values: Vec<Value>,
    /// Why the first column that could not be represented was rejected.
    unsupported: Option<String>,
}

impl RawRow {
    /// Creates an empty row that expects `length` columns.
    pub(crate) fn with_capacity(length: usize) -> Self {
        Self {
            columns: Columns::like(PREVIOUS.with_borrow(Clone::clone)),
            values: Vec::with_capacity(length),
            unsupported: None,
        }
    }

    pub(crate) fn push(
        &mut self,
        name: Option<&str>,
        type_name: Option<&str>,
        value: Result<Value, String>,
    ) {
        let name = name.unwrap_or_default();

        let value = value.unwrap_or_else(|reason| {
            self.unsupported
                .get_or_insert_with(|| format!("{reason} in column `{name}`"));
            Value::Null(None)
        });

        self.columns.push(name, type_name);
        self.values.push(value);
    }

    /// Reports a rejected column, or returns the finished row.
    pub(crate) fn finish(self) -> Result<DynamicRow, DieselError> {
        if let Some(reason) = self.unsupported {
            return Err(DieselError::Unsupported(reason));
        }

        let columns = self.columns.finish();
        PREVIOUS.with_borrow_mut(|previous| *previous = Some(columns.clone()));

        Ok(DynamicRow::from_shared(columns, self.values))
    }
}
