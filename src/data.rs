//! Backend-neutral values, rows and operation results.

// -------------------- Values --------------------

/// Owned, backend-neutral value returned from a database or used by an
/// application when mapping dynamic rows.
///
/// Temporal, decimal, UUID, and JSON values are represented explicitly as
/// strings for now. Adapters must not infer one of those types from arbitrary
/// text; applications should apply schema-aware conversion themselves.
#[derive(Debug, Clone, PartialEq)]
pub enum DatabaseValue {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    String(String),
    Bytes(Vec<u8>),
    Decimal(String),
    Json(String),
    Uuid(String),
    Date(String),
    Time(String),
    Timestamp(String),
    TimestampTz(String),
}

// -------------------- Rows --------------------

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
    /// # Panics
    ///
    /// Panics if `columns` and `values` differ in length.
    pub fn new(columns: Vec<ColumnInfo>, values: Vec<DatabaseValue>) -> Self {
        assert_eq!(columns.len(), values.len(), "column/value count mismatch");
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

// -------------------- Results --------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InsertResult {
    pub rows_affected: u64,
    pub last_insert_id: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UpdateResult {
    pub rows_affected: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeleteResult {
    pub rows_affected: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MergeResult {
    pub rows_affected: u64,
}
