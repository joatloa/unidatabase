//! Column metadata shared by the rows of a result.
//!
//! The rows of a query nearly always have the same columns, so each row takes
//! the metadata of the one before it, and allocates only when it differs.

use std::sync::Arc;

use crate::interface::ColumnInfo;

// -------------------- Columns --------------------

/// Collects the columns of one row, reusing an earlier row's if they match.
#[derive(Default)]
pub(crate) struct Columns {
    /// The earlier row's columns, while this row agrees with them.
    shared: Option<Arc<[ColumnInfo]>>,
    /// This row's own columns, once it has disagreed.
    own: Vec<ColumnInfo>,
    /// How many of `shared` this row has confirmed.
    matched: usize,
}

impl Columns {
    pub(crate) fn like(earlier: Option<Arc<[ColumnInfo]>>) -> Self {
        Self {
            shared: earlier,
            ..Self::default()
        }
    }

    pub(crate) fn push(&mut self, name: &str, type_name: Option<&str>) {
        if let Some(shared) = &self.shared {
            let same = shared.get(self.matched).is_some_and(|column| {
                column.name == name && column.type_name.as_deref() == type_name
            });

            if same {
                self.matched += 1;
                return;
            }

            self.own = shared[..self.matched].to_vec();
            self.shared = None;
        }

        self.own.push(ColumnInfo {
            name: name.to_owned(),
            type_name: type_name.map(str::to_owned),
            nullable: None,
        });
    }

    pub(crate) fn finish(self) -> Arc<[ColumnInfo]> {
        match self.shared {
            Some(shared) if shared.len() == self.matched => shared,
            // This row has fewer columns than the earlier one.
            Some(shared) => shared[..self.matched].into(),
            None => self.own.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(earlier: Option<Arc<[ColumnInfo]>>, names: &[&str]) -> Arc<[ColumnInfo]> {
        let mut columns = Columns::like(earlier);

        for name in names {
            columns.push(name, Some("TEXT"));
        }

        columns.finish()
    }

    #[test]
    fn equal_rows_share_and_different_rows_do_not() {
        let first = collect(None, &["a", "b"]);
        let same = collect(Some(first.clone()), &["a", "b"]);
        assert!(Arc::ptr_eq(&first, &same));

        for names in [&["a"][..], &["a", "c"], &["a", "b", "c"], &[]] {
            let other = collect(Some(first.clone()), names);
            let found: Vec<&str> = other.iter().map(|column| column.name.as_str()).collect();
            assert_eq!(found, names);
        }
    }
}
