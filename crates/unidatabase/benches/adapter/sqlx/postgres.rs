//! PostgreSQL, at `SQLX_POSTGRES_URL`.

use ::sqlx::{PgConnection, PgPool, postgres::PgPoolOptions};

sqlx_benches!(
    "postgres",
    PgConnection,
    PgPool,
    PgPoolOptions,
    |n| format!("${n}")
);

pub fn benches(c: &mut Criterion) {
    let Ok(url) = std::env::var("SQLX_POSTGRES_URL") else {
        eprintln!("skipping PostgreSQL: SQLX_POSTGRES_URL is not set");
        return;
    };
    let runtime = Runtime::new().expect("start a runtime");

    run(c, &runtime, &url);
}
