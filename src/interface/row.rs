//! Result rows and their conversion into application types.

use std::sync::Arc;

use crate::interface::{DecodeError, Value};

// -------------------- Columns and Rows --------------------

/// Metadata of one result column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnInfo {
    /// The column name or alias.
    pub name: String,
    /// The database's type name, if the driver reports it.
    pub type_name: Option<String>,
    /// Whether the column is nullable, if the driver reports it.
    pub nullable: Option<bool>,
}

impl ColumnInfo {
    /// Creates metadata that carries only a name.
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            type_name: None,
            nullable: None,
        }
    }
}

/// An owned result row whose shape is known only at run time.
///
/// # Examples
///
/// ```
/// use unidatabase::{ColumnInfo, DynamicRow, Value};
///
/// let row = DynamicRow::new(
///     vec![ColumnInfo::named("id"), ColumnInfo::named("name")],
///     vec![Value::Int(7), Value::Text("Ada".into())],
/// );
///
/// assert_eq!(row.try_get::<i64>("id")?, 7);
/// assert_eq!(row.get("name"), Some(&Value::Text("Ada".into())));
/// assert!(row.try_get::<i64>("missing").is_err());
/// # Ok::<(), unidatabase::DecodeError>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicRow {
    /// Shared by the rows of a result.
    columns: Arc<[ColumnInfo]>,
    values: Vec<Value>,
}

impl DynamicRow {
    /// Creates a row from parallel columns and values.
    ///
    /// # Panics
    ///
    /// Panics if the two differ in length.
    pub fn new(columns: Vec<ColumnInfo>, values: Vec<Value>) -> Self {
        Self::from_shared(columns.into(), values)
    }

    /// Creates a row whose columns are shared with other rows.
    ///
    /// Use this when building many rows of the same shape, so that the column
    /// metadata is allocated once.
    ///
    /// # Panics
    ///
    /// Panics if the two differ in length.
    pub fn from_shared(columns: Arc<[ColumnInfo]>, values: Vec<Value>) -> Self {
        assert_eq!(columns.len(), values.len(), "column/value count mismatch");
        Self { columns, values }
    }

    /// The columns, in result order.
    pub fn columns(&self) -> &[ColumnInfo] {
        &self.columns
    }

    /// The values, in column order.
    pub fn values(&self) -> &[Value] {
        &self.values
    }

    /// Takes the row apart without copying.
    pub fn into_parts(self) -> (Arc<[ColumnInfo]>, Vec<Value>) {
        (self.columns, self.values)
    }

    /// The value of the first column with this name.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.values.get(self.position(name)?)
    }

    /// Decodes the value of the first column with this name.
    ///
    /// # Errors
    ///
    /// Fails if there is no such column or its value is not a `T`.
    pub fn try_get<T: FromValue>(&self, name: &str) -> Result<T, DecodeError> {
        let value = self
            .get(name)
            .ok_or_else(|| DecodeError::new(format!("no column named `{name}`")))?;
        decode_column(name, value.clone())
    }

    /// Like [`try_get`](Self::try_get), but moves the value out of the row,
    /// which avoids copying text and bytes. It leaves `NULL` behind, so read
    /// each column once.
    ///
    /// # Errors
    ///
    /// Fails if there is no such column or its value is not a `T`.
    pub fn try_take<T: FromValue>(&mut self, name: &str) -> Result<T, DecodeError> {
        let index = self
            .position(name)
            .ok_or_else(|| DecodeError::new(format!("no column named `{name}`")))?;
        let value = std::mem::replace(&mut self.values[index], Value::Null(None));
        decode_column(name, value)
    }

    /// The position of the first column with this name.
    fn position(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|column| column.name == name)
    }
}

fn decode_column<T: FromValue>(name: &str, value: Value) -> Result<T, DecodeError> {
    T::from_value(value).map_err(|error| DecodeError::new(format!("column `{name}`: {error}")))
}

// -------------------- Value Decoding --------------------

/// Decodes a single [`Value`].
///
/// Implemented for `bool`, the integers from `i8` to `i128` and from `u8` to
/// `u64`, `f32`, `f64`, `String`, `Vec<u8>`, [`Value`] itself and `Option` of any
/// of these. `NULL` decodes only into an `Option` or a `Value`.
///
/// The `chrono` feature adds `NaiveDate`, `NaiveTime`, `NaiveDateTime` and
/// `DateTime<Utc>`; the `uuid` feature adds `Uuid`; the `json` feature adds
/// `serde_json::Value`. All three are enabled by `uniquery-types`.
pub trait FromValue: Sized {
    /// Converts the value.
    ///
    /// # Errors
    ///
    /// Fails if the value has the wrong type or is out of range.
    fn from_value(value: Value) -> Result<Self, DecodeError>;
}

fn mismatch(expected: &str, found: &Value) -> DecodeError {
    let found = match found.value_type() {
        _ if found.is_null() => "NULL".to_owned(),
        Some(kind) => format!("{kind:?}"),
        None => "unknown".to_owned(),
    };
    DecodeError::new(format!("expected {expected}, found {found}"))
}

impl FromValue for Value {
    fn from_value(value: Value) -> Result<Self, DecodeError> {
        Ok(value)
    }
}

impl<T: FromValue> FromValue for Option<T> {
    fn from_value(value: Value) -> Result<Self, DecodeError> {
        if value.is_null() {
            Ok(None)
        } else {
            T::from_value(value).map(Some)
        }
    }
}

// -------------------- Scalar Decoding --------------------

/// Booleans also decode from the integers 0 and 1, which is how SQLite and
/// MySQL commonly store them.
impl FromValue for bool {
    fn from_value(value: Value) -> Result<Self, DecodeError> {
        match value {
            Value::Bool(v) => Ok(v),
            Value::Int(0) | Value::UInt(0) => Ok(false),
            Value::Int(1) | Value::UInt(1) => Ok(true),
            other => Err(mismatch("a boolean", &other)),
        }
    }
}

macro_rules! from_integer {
    ($($rust:ty),*) => {$(
        impl FromValue for $rust {
            fn from_value(value: Value) -> Result<Self, DecodeError> {
                let out_of_range = || DecodeError::new(concat!("out of range for ", stringify!($rust)));
                match value {
                    Value::Int(v) => <$rust>::try_from(v).ok().ok_or_else(out_of_range),
                    Value::UInt(v) => <$rust>::try_from(v).ok().ok_or_else(out_of_range),
                    Value::BigInt(v) => <$rust>::try_from(v).ok().ok_or_else(out_of_range),
                    other => Err(mismatch("an integer", &other)),
                }
            }
        }
    )*};
}

from_integer!(i8, i16, i32, i64, i128, u8, u16, u32, u64);

impl FromValue for f64 {
    fn from_value(value: Value) -> Result<Self, DecodeError> {
        match value {
            Value::Float(v) => Ok(v),
            other => Err(mismatch("a float", &other)),
        }
    }
}

/// Rounds to the nearest `f32`. Fails if the value is too large for one.
impl FromValue for f32 {
    fn from_value(value: Value) -> Result<Self, DecodeError> {
        let wide = f64::from_value(value)?;
        let narrow = wide as f32;
        if narrow.is_infinite() && wide.is_finite() {
            return Err(DecodeError::new("out of range for f32"));
        }
        Ok(narrow)
    }
}

/// Also accepts the variants that hold a text form, such as `Uuid`.
impl FromValue for String {
    fn from_value(value: Value) -> Result<Self, DecodeError> {
        match value {
            Value::Text(v)
            | Value::Decimal(v)
            | Value::Uuid(v)
            | Value::Json(v)
            | Value::Date(v)
            | Value::Time(v)
            | Value::Timestamp(v)
            | Value::TimestampTz(v) => Ok(v),
            other => Err(mismatch("text", &other)),
        }
    }
}

impl FromValue for Vec<u8> {
    fn from_value(value: Value) -> Result<Self, DecodeError> {
        match value {
            Value::Bytes(v) => Ok(v),
            other => Err(mismatch("bytes", &other)),
        }
    }
}

// -------------------- Temporal Decoding --------------------

/// Text of a date or time, whether the driver reported a type for it or not.
#[cfg(feature = "chrono")]
fn temporal_text<'a>(value: &'a Value, expected: &str) -> Result<&'a str, DecodeError> {
    match value {
        Value::Text(v)
        | Value::Date(v)
        | Value::Time(v)
        | Value::Timestamp(v)
        | Value::TimestampTz(v) => Ok(v),
        Value::Bytes(v) => std::str::from_utf8(v).map_err(|_| mismatch(expected, value)),
        other => Err(mismatch(expected, other)),
    }
}

#[cfg(feature = "chrono")]
fn invalid(expected: &str, text: &str) -> DecodeError {
    DecodeError::new(format!("expected {expected}, found `{text}`"))
}

#[cfg(feature = "chrono")]
impl FromValue for chrono::NaiveDate {
    fn from_value(value: Value) -> Result<Self, DecodeError> {
        let text = temporal_text(&value, "a date")?;
        Self::parse_from_str(text, "%Y-%m-%d").map_err(|_| invalid("a date", text))
    }
}

#[cfg(feature = "chrono")]
impl FromValue for chrono::NaiveTime {
    fn from_value(value: Value) -> Result<Self, DecodeError> {
        let text = temporal_text(&value, "a time")?;
        Self::parse_from_str(text, "%H:%M:%S%.f").map_err(|_| invalid("a time", text))
    }
}

/// Accepts a space or `T` between the date and the time, and no offset.
#[cfg(feature = "chrono")]
impl FromValue for chrono::NaiveDateTime {
    fn from_value(value: Value) -> Result<Self, DecodeError> {
        let text = temporal_text(&value, "a timestamp")?;
        Self::parse_from_str(&text.replacen('T', " ", 1), "%Y-%m-%d %H:%M:%S%.f")
            .map_err(|_| invalid("a timestamp", text))
    }
}

/// Converts an offset to UTC. A timestamp without one is taken to be in UTC
/// already, which is how SQLite's `CURRENT_TIMESTAMP` writes it.
#[cfg(feature = "chrono")]
impl FromValue for chrono::DateTime<chrono::Utc> {
    fn from_value(value: Value) -> Result<Self, DecodeError> {
        let text = temporal_text(&value, "a timestamp")?;
        let spaced = text.replacen('T', " ", 1);
        chrono::DateTime::parse_from_str(&spaced, "%Y-%m-%d %H:%M:%S%.f%#z")
            .map(|time| time.with_timezone(&chrono::Utc))
            .or_else(|_| {
                chrono::NaiveDateTime::parse_from_str(&spaced, "%Y-%m-%d %H:%M:%S%.f")
                    .map(|time| time.and_utc())
            })
            .map_err(|_| invalid("a timestamp", text))
    }
}

// -------------------- UUID and JSON Decoding --------------------

/// Accepts the text form, or the 16 bytes of a binary column.
#[cfg(feature = "uuid")]
impl FromValue for uuid::Uuid {
    fn from_value(value: Value) -> Result<Self, DecodeError> {
        let parsed = match &value {
            Value::Uuid(v) | Value::Text(v) => Self::try_parse(v),
            Value::Bytes(v) if v.len() == 16 => Self::from_slice(v),
            Value::Bytes(v) => Self::try_parse_ascii(v),
            other => return Err(mismatch("a UUID", other)),
        };
        parsed.map_err(|error| DecodeError::new(format!("expected a UUID: {error}")))
    }
}

/// Parses JSON, which SQLite reports as text.
#[cfg(feature = "json")]
impl FromValue for serde_json::Value {
    fn from_value(value: Value) -> Result<Self, DecodeError> {
        let parsed = match &value {
            Value::Json(v) | Value::Text(v) => serde_json::from_str(v),
            Value::Bytes(v) => serde_json::from_slice(v),
            other => return Err(mismatch("JSON", other)),
        };
        parsed.map_err(|error| DecodeError::new(format!("expected JSON: {error}")))
    }
}

// -------------------- Row Decoding --------------------

/// Converts a result row into an application type.
///
/// Every method that returns rows is generic over this trait. It is
/// implemented for [`DynamicRow`] (no conversion) and for tuples of up to eight
/// [`FromValue`] types, which are matched to columns by position.
///
/// With the `derive` feature, `#[derive(FromRow)]` implements it for a struct,
/// matching each field to the column of the same name. Attributes change how a
/// field is read:
///
/// | Attribute | Effect |
/// |---|---|
/// | `#[unidatabase(rename = "...")]` | Reads another column |
/// | `#[unidatabase(default)]` | Uses `Default` if there is no such column |
/// | `#[unidatabase(skip)]` | Always uses `Default` |
/// | `#[unidatabase(flatten)]` | Reads a nested [`FromRow`] type from the same row |
/// | `#[unidatabase(try_from = "T")]` | Reads a `T` and converts it with `TryFrom` |
///
/// # Examples
///
/// ```
/// use unidatabase::{DecodeError, DynamicRow, FromRow};
///
/// struct User {
///     id: i64,
///     nickname: Option<String>,
/// }
///
/// impl FromRow for User {
///     fn from_row(mut row: DynamicRow) -> Result<Self, DecodeError> {
///         Ok(Self {
///             id: row.try_take("id")?,
///             nickname: row.try_take("nickname")?,
///         })
///     }
/// }
/// ```
pub trait FromRow: Sized {
    /// Converts the row.
    ///
    /// # Errors
    ///
    /// Fails if the row does not have the shape or types `Self` needs.
    fn from_row(row: DynamicRow) -> Result<Self, DecodeError>;
}

impl FromRow for DynamicRow {
    fn from_row(row: DynamicRow) -> Result<Self, DecodeError> {
        Ok(row)
    }
}

macro_rules! from_row_tuple {
    ($length:literal: $($name:ident)+) => {
        impl<$($name: FromValue),+> FromRow for ($($name,)+) {
            fn from_row(row: DynamicRow) -> Result<Self, DecodeError> {
                let (_, values) = row.into_parts();
                if values.len() != $length {
                    return Err(DecodeError::new(format!(
                        "expected {} columns, found {}",
                        $length,
                        values.len()
                    )));
                }
                let mut values = values.into_iter();
                // The length was checked above, so `next` cannot fail.
                Ok(($($name::from_value(values.next().unwrap_or(Value::Null(None)))?,)+))
            }
        }
    };
}

from_row_tuple!(1: A);
from_row_tuple!(2: A B);
from_row_tuple!(3: A B C);
from_row_tuple!(4: A B C D);
from_row_tuple!(5: A B C D E);
from_row_tuple!(6: A B C D E F);
from_row_tuple!(7: A B C D E F G);
from_row_tuple!(8: A B C D E F G H);
