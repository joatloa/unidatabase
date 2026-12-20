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
