//! SQLite, on a database file of its own.

use unidatabase::adapter::diesel::sqlite::{SqliteConnection, SqlitePool};

diesel_benches!(
    "sqlite",
    SqliteConnection,
    SqlitePool,
    ::diesel::sqlite::Sqlite,
    "SELECT CAST(1 AS BIGINT) AS id",
    crate::sql::question_mark
);

pub fn benches(c: &mut Criterion) {
    let url = format!("{}/bench_diesel.db", env!("CARGO_TARGET_TMPDIR"));
    let runtime = Runtime::new().expect("start a runtime");

    run(c, &runtime, &url);
}
