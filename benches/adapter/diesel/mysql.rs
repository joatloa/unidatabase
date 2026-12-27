//! MySQL, at `DIESEL_MYSQL_URL`.

use unidatabase::adapter::diesel::mysql::{MySqlConnection, MySqlPool};

diesel_benches!(
    "mysql",
    MySqlConnection,
    MySqlPool,
    ::diesel::mysql::Mysql,
    "SELECT CAST(1 AS SIGNED) AS id",
    crate::sql::question_mark
);

pub fn benches(c: &mut Criterion) {
    let Ok(url) = std::env::var("DIESEL_MYSQL_URL") else {
        eprintln!("skipping mysql: DIESEL_MYSQL_URL is not set");
        return;
    };
    let runtime = Runtime::new().expect("start a runtime");

    run(c, &runtime, &url);
}
