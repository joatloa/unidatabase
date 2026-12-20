//! Backend-neutral values, rows and operation results.
//!
//! Adapters decode driver-specific result sets into [`DynamicRow`]s of
//! [`DatabaseValue`]s, and report the outcome of writes through
//! [`InsertResult`], [`UpdateResult`], [`DeleteResult`] and [`MergeResult`].

// -------------------- Values --------------------

/// Owned, backend-neutral value returned from a database or used by an
/// application when mapping dynamic rows.
///
/// Temporal, decimal, UUID, and JSON values are represented explicitly as
/// strings for now. Adapters must not infer one of those types from arbitrary
/// text; applications should apply schema-aware conversion themselves.
///
/// # Examples
///
/// Mapping a value into an application type:
///
/// ```
/// use unidatabase::DatabaseValue;
///
/// fn as_email(value: &DatabaseValue) -> Option<&str> {
///     match value {
///         DatabaseValue::String(text) => Some(text),
///         _ => None,
///     }
/// }
///
/// assert_eq!(as_email(&DatabaseValue::String("a@example.com".into())), Some("a@example.com"));
/// assert_eq!(as_email(&DatabaseValue::Null), None);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub enum DatabaseValue {
    /// SQL `NULL`.
    Null,
    /// A boolean.
    Bool(bool),
    /// A signed 64-bit integer. SQLite integers always decode to this.
    Int(i64),
    /// An unsigned 64-bit integer.
    UInt(u64),
    /// A 64-bit floating point number.
    Float(f64),
    /// UTF-8 text.
    String(String),
    /// Raw bytes (a `BLOB`).
    Bytes(Vec<u8>),
    /// An exact decimal number, kept as its textual representation.
    Decimal(String),
    /// A JSON document, kept as its textual representation.
    Json(String),
    /// A UUID in its textual representation.
    Uuid(String),
    /// A calendar date in its textual representation.
    Date(String),
    /// A time of day in its textual representation.
    Time(String),
    /// A timestamp without a time zone, in its textual representation.
    Timestamp(String),
    /// A timestamp with a time zone, in its textual representation.
    TimestampTz(String),
}

// -------------------- Rows --------------------

/// Metadata describing one column of a result row.
///
/// `type_name` and `nullable` are `None` when the backend does not report
/// them for a given result set.
///
/// # Examples
///
/// ```
/// use unidatabase::ColumnInfo;
///
/// let column = ColumnInfo {
///     name: "email".to_owned(),
///     type_name: Some("TEXT".to_owned()),
///     nullable: None,
/// };
/// assert_eq!(column.name, "email");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnInfo {
    /// The column name or alias as returned by the database.
    pub name: String,
    /// The backend's declared or inferred type name, if reported.
    pub type_name: Option<String>,
    /// Whether the column may contain `NULL`, if reported.
    pub nullable: Option<bool>,
}

/// A dynamic result row. The row owns its values so it can outlive the
/// connection that produced it.
///
/// Columns and values are stored in parallel and in result order.
///
/// # Examples
///
/// Building a row and reading it back by position and by name:
///
/// ```
/// use unidatabase::{ColumnInfo, DatabaseValue, DynamicRow};
///
/// let column = |name: &str| ColumnInfo {
///     name: name.to_owned(),
///     type_name: None,
///     nullable: None,
/// };
///
/// let row = DynamicRow::new(
///     vec![column("id"), column("name")],
///     vec![DatabaseValue::Int(7), DatabaseValue::String("Ada".into())],
/// );
///
/// assert_eq!(row.columns().len(), 2);
/// assert_eq!(row.values()[0], DatabaseValue::Int(7));
/// assert_eq!(row.get("name"), Some(&DatabaseValue::String("Ada".into())));
/// assert_eq!(row.get("missing"), None);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicRow {
    columns: Vec<ColumnInfo>,
    values: Vec<DatabaseValue>,
}

impl DynamicRow {
    /// Creates a row from parallel column metadata and values.
    ///
    /// # Panics
    ///
    /// Panics if `columns` and `values` differ in length.
    ///
    /// # Examples
    ///
    /// ```
    /// use unidatabase::{ColumnInfo, DatabaseValue, DynamicRow};
    ///
    /// let row = DynamicRow::new(
    ///     vec![ColumnInfo { name: "n".into(), type_name: None, nullable: None }],
    ///     vec![DatabaseValue::Null],
    /// );
    /// assert_eq!(row.get("n"), Some(&DatabaseValue::Null));
    /// ```
    ///
    /// A length mismatch panics:
    ///
    /// ```should_panic
    /// use unidatabase::{DatabaseValue, DynamicRow};
    ///
    /// let _ = DynamicRow::new(vec![], vec![DatabaseValue::Null]);
    /// ```
    pub fn new(columns: Vec<ColumnInfo>, values: Vec<DatabaseValue>) -> Self {
        assert_eq!(columns.len(), values.len(), "column/value count mismatch");
        Self { columns, values }
    }

    /// Returns the column metadata, in result order.
    pub fn columns(&self) -> &[ColumnInfo] {
        &self.columns
    }

    /// Returns the values, in the same order as [`columns`](Self::columns).
    pub fn values(&self) -> &[DatabaseValue] {
        &self.values
    }

    /// Looks up a value by column name.
    ///
    /// Returns `None` if no column has that name. If several columns share a
    /// name (for example in a join without aliases), the first one wins; use
    /// [`values`](Self::values) to reach the others by position.
    ///
    /// # Examples
    ///
    /// ```
    /// use unidatabase::{ColumnInfo, DatabaseValue, DynamicRow};
    ///
    /// let col = |name: &str| ColumnInfo { name: name.into(), type_name: None, nullable: None };
    /// let row = DynamicRow::new(
    ///     vec![col("id"), col("id")],
    ///     vec![DatabaseValue::Int(1), DatabaseValue::Int(2)],
    /// );
    ///
    /// // First match wins; the duplicate is reachable by position.
    /// assert_eq!(row.get("id"), Some(&DatabaseValue::Int(1)));
    /// assert_eq!(row.values()[1], DatabaseValue::Int(2));
    /// ```
    pub fn get(&self, name: &str) -> Option<&DatabaseValue> {
        self.columns
            .iter()
            .position(|column| column.name == name)
            .and_then(|index| self.values.get(index))
    }
}

/// Read access to a result row, independent of its concrete type.
///
/// [`Searchable`](crate::capabilities::Searchable) returns rows of an
/// associated type bounded by this trait, so generic code can read results
/// without knowing the backend. [`DynamicRow`] is the implementation used by
/// the bundled adapters.
///
/// # Examples
///
/// Generic code that works with any row type:
///
/// ```
/// use unidatabase::{DatabaseRow, DatabaseValue};
///
/// fn id_of(row: &impl DatabaseRow) -> Option<i64> {
///     match row.get("id") {
///         Some(DatabaseValue::Int(id)) => Some(*id),
///         _ => None,
///     }
/// }
/// ```
pub trait DatabaseRow {
    /// Returns the column metadata, in result order.
    fn columns(&self) -> &[ColumnInfo];

    /// Looks up a value by column name; `None` if there is no such column.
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

/// Outcome of an [`Insertable::insert`](crate::capabilities::Insertable::insert).
///
/// # Examples
///
/// ```
/// use unidatabase::InsertResult;
///
/// let result = InsertResult { rows_affected: 1, last_insert_id: Some(42) };
/// assert_eq!(result.last_insert_id, Some(42));
/// // `Default` means "nothing inserted".
/// assert_eq!(InsertResult::default().rows_affected, 0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InsertResult {
    /// Number of rows inserted.
    pub rows_affected: u64,
    /// The row id generated for the insert, when the backend reports one.
    /// `None` if no row was inserted.
    pub last_insert_id: Option<i64>,
}

/// Outcome of an [`Updatable::update`](crate::capabilities::Updatable::update).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UpdateResult {
    /// Number of rows matched and updated.
    pub rows_affected: u64,
}

/// Outcome of a [`Deletable::delete`](crate::capabilities::Deletable::delete).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeleteResult {
    /// Number of rows deleted.
    pub rows_affected: u64,
}

/// Outcome of a [`Mergeable::merge`](crate::capabilities::Mergeable::merge).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MergeResult {
    /// Number of rows inserted, updated or deleted by the merge.
    pub rows_affected: u64,
}
