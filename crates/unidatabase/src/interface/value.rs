//! The single value type used for both parameters and results.

// -------------------- Value Types --------------------

/// The type of a [`Value`], also carried by typed `NULL`s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ValueType {
    /// Boolean.
    Bool,
    /// Signed 64-bit integer.
    Int,
    /// Unsigned 64-bit integer.
    UInt,
    /// Signed 128-bit integer.
    BigInt,
    /// 64-bit floating point.
    Float,
    /// UTF-8 text.
    Text,
    /// Raw bytes.
    Bytes,
    /// Exact decimal number.
    Decimal,
    /// UUID.
    Uuid,
    /// JSON document.
    Json,
    /// Calendar date.
    Date,
    /// Time of day.
    Time,
    /// Date and time without a time zone.
    Timestamp,
    /// Date and time with a time zone.
    TimestampTz,
}

// -------------------- Values --------------------

/// An owned, backend-neutral database value.
///
/// Decimal, UUID, JSON and temporal values hold their text form, which keeps
/// this module free of extra dependencies. Their variant still says what they
/// are, so an adapter can bind them with the native database type.
///
/// | Variant | Text form |
/// |---|---|
/// | `Decimal` | `-12.50` |
/// | `Uuid` | `67e55044-10b1-426f-9247-bb680e5fe0c8` |
/// | `Date` | `YYYY-MM-DD` |
/// | `Time` | `HH:MM:SS[.ffffff]` |
/// | `Timestamp` | `YYYY-MM-DD HH:MM:SS[.ffffff]` |
/// | `TimestampTz` | `YYYY-MM-DD HH:MM:SS[.ffffff]+00:00` |
///
/// # Examples
///
/// ```
/// use unidatabase::{Value, ValueType};
///
/// assert_eq!(Value::from(5_i32), Value::Int(5));
/// assert_eq!(Value::from(None::<i64>), Value::Null(Some(ValueType::Int)));
/// assert!(Value::Null(None).is_null());
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Value {
    /// SQL `NULL`, with its type when the producer knows it.
    Null(Option<ValueType>),
    /// Boolean.
    Bool(bool),
    /// Signed 64-bit integer.
    Int(i64),
    /// Unsigned 64-bit integer.
    UInt(u64),
    /// Signed 128-bit integer.
    BigInt(i128),
    /// 64-bit floating point.
    Float(f64),
    /// UTF-8 text.
    Text(String),
    /// Raw bytes.
    Bytes(Vec<u8>),
    /// Exact decimal number.
    Decimal(String),
    /// UUID.
    Uuid(String),
    /// JSON document.
    Json(String),
    /// Calendar date.
    Date(String),
    /// Time of day.
    Time(String),
    /// Date and time without a time zone.
    Timestamp(String),
    /// Date and time with a time zone.
    TimestampTz(String),
}

impl Value {
    /// Returns `true` for any `NULL`, typed or not.
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null(_))
    }

    /// The type of the value; `None` only for an untyped `NULL`.
    pub fn value_type(&self) -> Option<ValueType> {
        Some(match self {
            Self::Null(kind) => return *kind,
            Self::Bool(_) => ValueType::Bool,
            Self::Int(_) => ValueType::Int,
            Self::UInt(_) => ValueType::UInt,
            Self::BigInt(_) => ValueType::BigInt,
            Self::Float(_) => ValueType::Float,
            Self::Text(_) => ValueType::Text,
            Self::Bytes(_) => ValueType::Bytes,
            Self::Decimal(_) => ValueType::Decimal,
            Self::Uuid(_) => ValueType::Uuid,
            Self::Json(_) => ValueType::Json,
            Self::Date(_) => ValueType::Date,
            Self::Time(_) => ValueType::Time,
            Self::Timestamp(_) => ValueType::Timestamp,
            Self::TimestampTz(_) => ValueType::TimestampTz,
        })
    }
}

// -------------------- Conversions --------------------

/// A Rust type with a fixed [`ValueType`], so that `None` of that type becomes
/// a typed `NULL`.
pub trait HasValueType {
    /// The value type that values of `Self` convert into.
    const VALUE_TYPE: ValueType;
}

macro_rules! from_rust {
    ($($rust:ty => $variant:ident),* $(,)?) => {$(
        impl HasValueType for $rust {
            const VALUE_TYPE: ValueType = ValueType::$variant;
        }

        impl From<$rust> for Value {
            fn from(value: $rust) -> Self {
                Self::$variant(value.into())
            }
        }
    )*};
}

from_rust!(
    bool => Bool,
    i8 => Int, i16 => Int, i32 => Int, i64 => Int,
    u8 => UInt, u16 => UInt, u32 => UInt, u64 => UInt,
    i128 => BigInt,
    f32 => Float, f64 => Float,
    String => Text,
    &str => Text,
    Vec<u8> => Bytes,
    &[u8] => Bytes,
);

impl<T: Into<Value> + HasValueType> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        match value {
            Some(value) => value.into(),
            None => Self::Null(Some(T::VALUE_TYPE)),
        }
    }
}

/// Builds a parameter list from values of different types.
///
/// Each argument goes through [`Value::from`].
///
/// # Examples
///
/// ```
/// use unidatabase::{Value, params};
///
/// let parameters = params![1_i64, "Ada", true];
/// assert_eq!(parameters[1], Value::Text("Ada".into()));
/// assert!(params![].is_empty());
/// ```
#[macro_export]
macro_rules! params {
    ($($value:expr),* $(,)?) => {
        ::std::vec::Vec::<$crate::interface::Value>::from([
            $($crate::interface::Value::from($value)),*
        ])
    };
}
