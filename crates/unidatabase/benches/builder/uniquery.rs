//! The CPU cost of the interface, with no database involved.
//!
//! - `compile/*`: a built Uniquery query to SQL. `uniquery` is Uniquery on its
//!   own, `unidatabase` also converts the result into a [`Statement`].
//! - `timestamps`: the four timestamps of a session row. `typed` keeps them as
//!   `chrono` types, `text` formats and parses them as [`Value`] does.
//! - `decode_*`: a [`DynamicRow`] to an application type. `by_hand` takes the
//!   row apart without [`FromRow`], as the baseline.
//!
//! ```text
//! cargo bench --bench uniquery
//! ```

use std::hint::black_box;

use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use unidatabase::*;
use uniquery::{
    Insert, Select, col,
    compiler::{PostgresDialect, SqlCompiler},
    node::OperationNode,
    val,
};

// -------------------- Compilation --------------------

/// A primary key lookup.
fn select() -> Select {
    Select::from("users")
        .select(("id", "name", "score"))
        .where_(col("id").eq(val(1)))
}

/// Two joins, several filters, ordering and a page.
fn join() -> Select {
    Select::from("users")
        .select(("users.id", "users.name", "orders.total", "items.label"))
        .inner_join("orders", col("orders.user_id").eq(col("users.id")))
        .left_join("items", col("items.order_id").eq(col("orders.id")))
        .where_(col("users.score").gt(val(10)))
        .where_(col("users.name").ne(val("nobody")))
        .where_(col("orders.total").gte(val(100)))
        .order_by(col("orders.total").desc())
        .limit(val(20))
        .offset(val(40))
}

/// One statement with 300 parameters.
fn insert_100() -> Insert {
    let row = |id: i64| (id, format!("user {id}"), id * 10);

    (1..100).fold(
        Insert::into("users")
            .columns(("id", "name", "score"))
            .values(row(0)),
        |insert, id| insert.values(row(id)),
    )
}

/// Benchmarks one query both ways, building it outside the measurement.
macro_rules! compile_group {
    ($c:expr, $name:literal, $query:ident, $Input:ident) => {{
        let mut group = $c.benchmark_group(concat!("compile/", $name));

        group.bench_function("uniquery", |b| {
            b.iter_batched(
                || $query().build(),
                |node| PostgresDialect::compile_query(&OperationNode::from(node)).unwrap(),
                BatchSize::SmallInput,
            )
        });
        group.bench_function("unidatabase", |b| {
            b.iter_batched(
                || $query().build(),
                |node| $Input::<Postgres>::into_compiled(node).unwrap(),
                BatchSize::SmallInput,
            )
        });

        group.finish();
    }};
}

fn compile(c: &mut Criterion) {
    compile_group!(c, "select", select, Searchable);
    compile_group!(c, "join", join, Searchable);
    compile_group!(c, "insert_100", insert_100, Insertable);
}

// -------------------- Decoding --------------------

const ROWS: [usize; 3] = [1, 100, 10_000];

fn row(names: &[String], values: Vec<Value>) -> DynamicRow {
    let columns = names.iter().map(ColumnInfo::named).collect();

    DynamicRow::new(columns, values)
}

/// An id, a name and a score.
fn narrow_rows(count: usize) -> Vec<DynamicRow> {
    let names = ["id", "name", "score"].map(String::from);

    (0..count as i64)
        .map(|id| {
            row(
                &names,
                vec![
                    Value::Int(id),
                    Value::Text(format!("user {id}")),
                    Value::Float(id as f64),
                ],
            )
        })
        .collect()
}

/// Twenty columns, integers and text alternating.
fn wide_names() -> Vec<String> {
    (0..20).map(|column| format!("column_{column}")).collect()
}

fn wide_rows(names: &[String], count: usize) -> Vec<DynamicRow> {
    (0..count as i64)
        .map(|id| {
            let values = (0..names.len())
                .map(|column| match column % 2 {
                    0 => Value::Int(id),
                    _ => Value::Text(format!("value {id}")),
                })
                .collect();

            row(names, values)
        })
        .collect()
}

struct User {
    _id: i64,
    _name: String,
    _score: f64,
}

/// Looks its columns up by name, as a derived [`FromRow`] does.
impl FromRow for User {
    fn from_row(mut row: DynamicRow) -> Result<Self, DecodeError> {
        Ok(Self {
            _id: row.try_take("id")?,
            _name: row.try_take("name")?,
            _score: row.try_take("score")?,
        })
    }
}

fn decode<R: FromRow>(rows: Vec<DynamicRow>) -> Vec<R> {
    rows.into_iter()
        .map(|row| R::from_row(row).unwrap())
        .collect()
}

fn decode_narrow(c: &mut Criterion) {
    let mut group = c.benchmark_group("decode_narrow");

    for count in ROWS {
        let rows = narrow_rows(count);
        group.throughput(Throughput::Elements(count as u64));

        group.bench_function(BenchmarkId::new("by_hand", count), |b| {
            b.iter_batched(
                || rows.clone(),
                |rows| {
                    rows.into_iter()
                        .map(|row| {
                            let mut values = row.into_parts().1.into_iter();
                            match (values.next(), values.next(), values.next()) {
                                (
                                    Some(Value::Int(id)),
                                    Some(Value::Text(name)),
                                    Some(Value::Float(score)),
                                ) => (id, name, score),
                                other => panic!("unexpected row: {other:?}"),
                            }
                        })
                        .collect::<Vec<_>>()
                },
                BatchSize::LargeInput,
            )
        });
        group.bench_function(BenchmarkId::new("tuple", count), |b| {
            b.iter_batched(
                || rows.clone(),
                decode::<(i64, String, f64)>,
                BatchSize::LargeInput,
            )
        });
        group.bench_function(BenchmarkId::new("by_name", count), |b| {
            b.iter_batched(|| rows.clone(), decode::<User>, BatchSize::LargeInput)
        });
    }

    group.finish();
}

/// Tuples stop at eight columns, so wide rows are decoded into a `Vec`.
fn decode_wide(c: &mut Criterion) {
    let mut group = c.benchmark_group("decode_wide");
    let names = wide_names();

    for count in ROWS {
        let rows = wide_rows(&names, count);
        group.throughput(Throughput::Elements(count as u64));

        group.bench_function(BenchmarkId::new("by_hand", count), |b| {
            b.iter_batched(
                || rows.clone(),
                |rows| {
                    rows.into_iter()
                        .map(|row| row.into_parts().1)
                        .collect::<Vec<_>>()
                },
                BatchSize::LargeInput,
            )
        });
        group.bench_function(BenchmarkId::new("by_name", count), |b| {
            b.iter_batched(
                || rows.clone(),
                |rows| {
                    rows.into_iter()
                        .map(|mut row| {
                            names
                                .iter()
                                .map(|name| row.try_take::<Value>(black_box(name)).unwrap())
                                .collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>()
                },
                BatchSize::LargeInput,
            )
        });
    }

    group.finish();
}

/// What storing timestamps as text costs, compared to a query's round trip.
#[cfg(feature = "uniquery-types")]
fn timestamps(c: &mut Criterion) {
    use chrono::{DateTime, NaiveDateTime};

    let mut group = c.benchmark_group("timestamps");
    let names = ["expires_at", "last_used_at", "created_at", "updated_at"].map(String::from);
    let times: [NaiveDateTime; 4] = std::array::from_fn(|n| {
        DateTime::from_timestamp_micros(1_790_000_000_123_456 + n as i64 * 86_400_000_001)
            .unwrap()
            .naive_utc()
    });
    let insert = |times: [NaiveDateTime; 4]| {
        Insert::into("sessions")
            .columns(("expires_at", "last_used_at", "created_at", "updated_at"))
            .values(times)
            .build()
    };
    let statement: Statement = Insertable::<Postgres>::into_compiled(insert(times)).unwrap();
    let rows = row(&names, statement.parameters);

    group.bench_function("write/typed", |b| {
        b.iter_batched(
            || insert(times),
            |node| PostgresDialect::compile_query(&OperationNode::from(node)).unwrap(),
            BatchSize::SmallInput,
        )
    });
    group.bench_function("write/text", |b| {
        b.iter_batched(
            || insert(times),
            |node| Insertable::<Postgres>::into_compiled(node).unwrap(),
            BatchSize::SmallInput,
        )
    });
    group.bench_function("read/text", |b| {
        b.iter_batched(
            || rows.clone(),
            |mut row| {
                names
                    .each_ref()
                    .map(|name| row.try_take::<NaiveDateTime>(black_box(name)).unwrap())
            },
            BatchSize::SmallInput,
        )
    });

    group.finish();
}

#[cfg(not(feature = "uniquery-types"))]
fn timestamps(_: &mut Criterion) {}

criterion_group!(benches, compile, timestamps, decode_narrow, decode_wide);
criterion_main!(benches);
