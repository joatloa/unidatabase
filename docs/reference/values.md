---
title: Values
description: The type behind every parameter and column.
icon: braces
---

`Value` holds one value, in the same form for every database. You rarely write it yourself: `params!` creates values, and [`FromRow`](../guides/reading-rows.md) reads them.

```rust
use unidatabase::{Value, params};

let values = params![1_i64, "Ada", true, None::<String>];

assert_eq!(values.len(), 4);
assert_eq!(values[1], Value::Text("Ada".to_owned()));
```

| Variant | Holds |
|---|---|
| `Null` | No value, optionally with the type that it would have |
| `Bool` | `true` or `false` |
| `Int`, `UInt`, `BigInt` | Whole numbers: `i64`, `u64` and `i128` |
| `Float` | `f64` |
| `Text` | A string |
| `Bytes` | Raw bytes |
| `Decimal`, `Uuid`, `Json` | The value as text |
| `Date`, `Time` | The value as text |
| `Timestamp` | Date and time without a time zone |
| `TimestampTz` | Date and time with a time zone |

## Conversions when reading

- **Integers** convert into every integer type that they fit into.
- **Booleans** also accept the integers `0` and `1`.
- **`DateTime<Utc>`** converts a time zone to UTC. Without one, the value is taken to be UTC.
- **`Uuid`** accepts text, or 16 bytes.
- **`String`** also accepts decimals, UUIDs, JSON, dates and times.
- **`NULL`** only converts into an `Option`, or into `Value` itself.

Anything else is a `DecodeError` that names the column if it is read by name.
