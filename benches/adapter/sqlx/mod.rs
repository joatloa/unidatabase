//! Unidatabase's SQLx adapter against SQLx on its own.
//!
//! Every benchmark comes as a `native` and a `unidatabase` measurement of the
//! same SQL, with the same owned parameters, on the same kind of connection.
//! The difference between the two is what the adapter costs.
//!
//! All tables are temporary and live on one connection, so nothing is left
//! behind. PostgreSQL and MySQL are skipped unless `SQLX_POSTGRES_URL` and
//! `SQLX_MYSQL_URL` are set.
//!
//! ```text
//! cargo bench --features sqlx-all --bench sqlx
//! cargo bench --features sqlx-all --bench sqlx -- sqlx/sqlite/fetch_wide
//! ```

use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};

#[path = "../../common/sql.rs"]
mod sql;
#[macro_use]
mod suite;

#[cfg(feature = "sqlx-mysql")]
mod mysql;
#[cfg(feature = "sqlx-postgres")]
mod postgres;
#[cfg(feature = "sqlx-sqlite")]
mod sqlite;

fn all(c: &mut Criterion) {
    #[cfg(feature = "sqlx-sqlite")]
    sqlite::benches(c);
    #[cfg(feature = "sqlx-postgres")]
    postgres::benches(c);
    #[cfg(feature = "sqlx-mysql")]
    mysql::benches(c);
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .sample_size(50)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(3));
    targets = all
}
criterion_main!(benches);
