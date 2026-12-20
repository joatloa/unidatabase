use crate::DatabaseValue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnInfo {
    pub name: String,
    pub type_name: Option<String>,
    pub nullable: Option<bool>,
}

/// A dynamic result row. The row owns its values so it can outlive the
/// connection that produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicRow {
    columns: Vec<ColumnInfo>,
    values: Vec<DatabaseValue>,
}

impl DynamicRow {
    pub fn new(columns: Vec<ColumnInfo>, values: Vec<DatabaseValue>) -> Self {
        debug_assert_eq!(columns.len(), values.len());
        Self { columns, values }
    }

    pub fn columns(&self) -> &[ColumnInfo] {
        &self.columns
    }
    pub fn values(&self) -> &[DatabaseValue] {
        &self.values
    }

    pub fn get(&self, name: &str) -> Option<&DatabaseValue> {
        self.columns
            .iter()
            .position(|column| column.name == name)
            .and_then(|index| self.values.get(index))
    }
}

pub trait DatabaseRow {
    fn columns(&self) -> &[ColumnInfo];
    fn get(&self, name: &str) -> Option<&DatabaseValue>;
}

impl DatabaseRow for DynamicRow {
    fn columns(&self) -> &[ColumnInfo] {
        self.columns()
    }
    fn get(&self, name: &str) -> Option<&DatabaseValue> {
        self.get(name)
    }
}
