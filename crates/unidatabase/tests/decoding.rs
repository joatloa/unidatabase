//! Decoding into `chrono` and `uuid` types, and `#[derive(FromRow)]`.
#![cfg(all(
    feature = "derive",
    feature = "chrono",
    feature = "uuid",
    feature = "json"
))]

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use unidatabase::*;
use uuid::Uuid;

// -------------------- Helpers --------------------

fn row(columns: &[(&str, Value)]) -> DynamicRow {
    DynamicRow::new(
        columns.iter().map(|(n, _)| ColumnInfo::named(*n)).collect(),
        columns.iter().map(|(_, v)| v.clone()).collect(),
    )
}

// -------------------- Chrono Types --------------------

#[test]
fn dates_and_times() {
    let date = NaiveDate::from_ymd_opt(2026, 3, 4).unwrap();
    let time = NaiveTime::from_hms_micro_opt(5, 6, 7, 123_456).unwrap();
    let both = NaiveDateTime::new(date, time);

    // ----- Dates and Times
    assert_eq!(
        NaiveDate::from_value(Value::Date("2026-03-04".into())).unwrap(),
        date
    );
    assert_eq!(
        NaiveTime::from_value(Value::Time("05:06:07.123456".into())).unwrap(),
        time
    );

    // ----- Timestamps Without Offset
    for text in ["2026-03-04 05:06:07.123456", "2026-03-04T05:06:07.123456"] {
        let value = Value::Text(text.into());
        assert_eq!(NaiveDateTime::from_value(value.clone()).unwrap(), both);
        assert_eq!(DateTime::<Utc>::from_value(value).unwrap(), both.and_utc());
    }

    // ----- Timestamps With Offset
    for text in [
        "2026-03-04 05:06:07.123456+00:00",
        "2026-03-04 07:06:07.123456+02",
        "2026-03-04T05:06:07.123456Z",
    ] {
        let value = Value::TimestampTz(text.into());
        assert_eq!(
            DateTime::<Utc>::from_value(value).unwrap(),
            both.and_utc(),
            "{text}"
        );
    }

    // ----- Invalid Values
    assert!(NaiveDate::from_value(Value::Text("soon".into())).is_err());
    assert!(NaiveDate::from_value(Value::Int(1)).is_err());
}

// -------------------- UUIDs --------------------

#[test]
fn uuids() {
    let id = Uuid::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
    for value in [
        Value::Uuid(id.to_string()),
        Value::Text(id.to_string()),
        Value::Bytes(id.as_bytes().to_vec()),
        Value::Bytes(id.to_string().into_bytes()),
    ] {
        assert_eq!(Uuid::from_value(value).unwrap(), id);
    }
    assert!(Uuid::from_value(Value::Text("nope".into())).is_err());
}

// -------------------- Derived Rows --------------------

#[derive(Debug, PartialEq, FromRow)]
struct User {
    id: i64,
    #[unidatabase(rename = "emailAddress")]
    email: String,
    r#type: Option<String>,
}

#[test]
fn derived_rows_match_columns_by_name() {
    let user = User::from_row(row(&[
        ("type", Value::Null(None)),
        ("emailAddress", Value::Text("a@b.c".into())),
        ("extra", Value::Int(0)),
        ("id", Value::Int(7)),
    ]))
    .unwrap();
    assert_eq!(
        user,
        User {
            id: 7,
            email: "a@b.c".into(),
            r#type: None
        }
    );

    assert!(User::from_row(row(&[("id", Value::Int(7))])).is_err());
}

/// A wrapper whose conversion can fail.
#[derive(Debug, PartialEq)]
struct Even(i64);

impl TryFrom<i64> for Even {
    type Error = String;

    fn try_from(value: i64) -> Result<Self, String> {
        match value % 2 {
            0 => Ok(Self(value)),
            _ => Err(format!("{value} is odd")),
        }
    }
}

#[derive(Debug, PartialEq, FromRow)]
struct Address {
    city: String,
    id: i64,
}

#[derive(Debug, PartialEq, FromRow)]
struct Contact {
    phone: Option<String>,
}

#[derive(Debug, PartialEq, FromRow)]
struct Person {
    id: i64,
    /// The same column as `id`, read twice.
    #[unidatabase(rename = "id", try_from = "i64")]
    even: Even,
    #[unidatabase(flatten)]
    address: Address,
    #[unidatabase(flatten)]
    contact: Contact,
    #[unidatabase(default)]
    visits: i32,
    #[unidatabase(skip)]
    cached: Vec<String>,
    // Named like a variable of the generated code.
    row: String,
}

#[test]
fn derive_attributes() {
    let columns = |id| {
        vec![
            ("id", Value::Int(id)),
            ("city", Value::Text("Cluj".into())),
            ("phone", Value::Text("112".into())),
            ("row", Value::Text("r".into())),
        ]
    };
    let person = Person::from_row(row(&columns(4))).unwrap();
    assert_eq!(
        person,
        Person {
            id: 4,
            even: Even(4),
            address: Address {
                city: "Cluj".into(),
                id: 4
            },
            contact: Contact {
                phone: Some("112".into())
            },
            visits: 0,
            cached: Vec::new(),
            row: "r".into(),
        }
    );

    // A present column is read despite `default`, and must be valid.
    let mut with_visits = columns(4);
    with_visits.push(("visits", Value::Int(3)));
    assert_eq!(Person::from_row(row(&with_visits)).unwrap().visits, 3);
    with_visits.last_mut().unwrap().1 = Value::Null(None);
    assert!(Person::from_row(row(&with_visits)).is_err());

    let error = Person::from_row(row(&columns(3))).unwrap_err();
    assert!(
        error.to_string().contains("column `id`: 3 is odd"),
        "{error}"
    );
}

#[derive(Debug, PartialEq, FromRow)]
struct Twice {
    name: String,
    #[unidatabase(rename = "name")]
    again: Option<String>,
}

#[derive(Debug, PartialEq, FromRow)]
struct Generic<T, U> {
    value: T,
    #[unidatabase(default)]
    other: U,
}

#[test]
fn moved_values_are_not_lost() {
    let columns = [("name", Value::Text("ada".into()))];
    assert_eq!(
        Twice::from_row(row(&columns)).unwrap(),
        Twice {
            name: "ada".into(),
            again: Some("ada".into())
        }
    );

    let mut taken = row(&columns);
    assert_eq!(taken.try_take::<String>("name").unwrap(), "ada");
    assert_eq!(taken.get("name"), Some(&Value::Null(None)));
    assert!(taken.try_take::<String>("missing").is_err());

    let generic: Generic<i64, String> =
        FromRow::from_row(row(&[("value", Value::Int(1))])).unwrap();
    assert_eq!(
        generic,
        Generic {
            value: 1,
            other: String::new()
        }
    );
}

// -------------------- Numbers and JSON --------------------

#[test]
fn numbers_are_range_checked() {
    assert_eq!(i8::from_value(Value::Int(-128)).unwrap(), -128);
    assert!(i8::from_value(Value::Int(128)).is_err());
    assert_eq!(i16::from_value(Value::Int(-1)).unwrap(), -1);
    assert_eq!(u8::from_value(Value::UInt(255)).unwrap(), 255);
    assert!(u8::from_value(Value::Int(-1)).is_err());
    assert_eq!(u16::from_value(Value::Int(65535)).unwrap(), 65535);
    assert!(u32::from_value(Value::Int(1 << 32)).is_err());
    assert_eq!(
        i128::from_value(Value::BigInt(i128::MAX)).unwrap(),
        i128::MAX
    );
    assert_eq!(f32::from_value(Value::Float(1.5)).unwrap(), 1.5);
    assert!(f32::from_value(Value::Float(1e300)).is_err());
    assert!(
        f32::from_value(Value::Float(f64::INFINITY))
            .unwrap()
            .is_infinite()
    );
}

#[test]
fn json_values() {
    let expected = serde_json::json!({ "a": [1, null] });
    let text = expected.to_string();
    for value in [
        Value::Json(text.clone()),
        Value::Text(text.clone()),
        Value::Bytes(text.into_bytes()),
    ] {
        assert_eq!(serde_json::Value::from_value(value).unwrap(), expected);
    }
    assert!(serde_json::Value::from_value(Value::Text("{".into())).is_err());
    assert!(serde_json::Value::from_value(Value::Int(1)).is_err());
}
