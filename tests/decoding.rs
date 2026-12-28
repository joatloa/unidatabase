//! Decoding into `chrono` and `uuid` types, and `#[derive(FromRow)]`.
#![cfg(all(feature = "derive", feature = "chrono", feature = "uuid"))]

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
