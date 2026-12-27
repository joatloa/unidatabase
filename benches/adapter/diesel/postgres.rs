//! PostgreSQL, at `DIESEL_POSTGRES_URL`.

use unidatabase::adapter::diesel::postgres::{PgConnection, PgPool};

diesel_benches!(
    "postgres",
    PgConnection,
    PgPool,
    ::diesel::pg::Pg,
    "SELECT CAST(1 AS BIGINT) AS id",
    |n| format!("${n}")
);

pub fn benches(c: &mut Criterion) {
    let Ok(url) = std::env::var("DIESEL_POSTGRES_URL") else {
        eprintln!("skipping postgres: DIESEL_POSTGRES_URL is not set");
        return;
    };
    let runtime = Runtime::new().expect("start a runtime");

    run(c, &runtime, &url);
}
