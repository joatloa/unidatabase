//! MySQL, at `SQLX_MYSQL_URL`.

use ::sqlx::{MySqlConnection, MySqlPool, mysql::MySqlPoolOptions};

sqlx_benches!(
    "mysql",
    MySqlConnection,
    MySqlPool,
    MySqlPoolOptions,
    suite::question_mark
);

pub fn benches(c: &mut Criterion) {
    let Ok(url) = std::env::var("SQLX_MYSQL_URL") else {
        eprintln!("skipping MySQL: SQLX_MYSQL_URL is not set");
        return;
    };
    let runtime = Runtime::new().expect("start a runtime");

    run(c, &runtime, &url);
}
