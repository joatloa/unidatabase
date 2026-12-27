//! A result row on its way from Diesel to a [`DynamicRow`].
//!
//! Each database module implements `QueryableByName` for [`RawRow`], which is
//! how Diesel hands over columns whose types are not known in advance.

use super::DieselError;
use crate::interface::{ColumnInfo, DynamicRow, Value};

// -------------------- Row --------------------

/// The decoded columns of one row.
#[derive(Default)]
pub(crate) struct RawRow {
    columns: Vec<ColumnInfo>,
    values: Vec<Value>,
    /// Why the first column that could not be represented was rejected.
    unsupported: Option<String>,
}

impl RawRow {
    pub(crate) fn push(
        &mut self,
        name: Option<&str>,
        type_name: Option<&str>,
        value: Result<Value, String>,
    ) {
        let name = name.unwrap_or_default().to_owned();

        let value = value.unwrap_or_else(|reason| {
            self.unsupported
                .get_or_insert_with(|| format!("{reason} in column `{name}`"));
            Value::Null(None)
        });

        self.columns.push(ColumnInfo {
            name,
            type_name: type_name.map(str::to_owned),
            nullable: None,
        });
        self.values.push(value);
    }

    /// Reports a rejected column, or returns the finished row.
    pub(crate) fn finish(self) -> Result<DynamicRow, DieselError> {
        match self.unsupported {
            Some(reason) => Err(DieselError::Unsupported(reason)),
            None => Ok(DynamicRow::new(self.columns, self.values)),
        }
    }
}
