//! SQLite, on a database file of its own.

use ::sqlx::{SqliteConnection, SqlitePool, sqlite::SqlitePoolOptions};

sqlx_benches!(
    "sqlite",
    SqliteConnection,
    SqlitePool,
    SqlitePoolOptions,
    suite::question_mark
);

pub fn benches(c: &mut Criterion) {
    let path = format!("{}/bench_sqlx.db", env!("CARGO_TARGET_TMPDIR"));
    let url = format!("sqlite://{path}?mode=rwc");
    let runtime = Runtime::new().expect("start a runtime");

    run(c, &runtime, &url);
}
