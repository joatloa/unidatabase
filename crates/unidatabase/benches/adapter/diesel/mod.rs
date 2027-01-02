//! Unidatabase's Diesel adapter against Diesel Async on its own.
//!
//! Every benchmark comes as a `native` and a `unidatabase` measurement of the
//! same SQL, with the same owned parameters, on the same kind of connection.
//! The difference between the two is what the adapter costs.
//!
//! All tables are temporary and live on one connection, so nothing is left
//! behind. PostgreSQL and MySQL are skipped unless `DIESEL_POSTGRES_URL` and
//! `DIESEL_MYSQL_URL` are set.
//!
//! ```text
//! cargo bench --features diesel-all --bench diesel
//! cargo bench --features diesel-all --bench diesel -- diesel/sqlite/fetch_wide
//! ```

use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};

#[path = "../../common/sql.rs"]
mod sql;
#[macro_use]
mod suite;

#[cfg(feature = "diesel-mysql")]
mod mysql;
#[cfg(feature = "diesel-postgres")]
mod postgres;
#[cfg(feature = "diesel-sqlite")]
mod sqlite;

fn all(c: &mut Criterion) {
    #[cfg(feature = "diesel-sqlite")]
    sqlite::benches(c);
    #[cfg(feature = "diesel-postgres")]
    postgres::benches(c);
    #[cfg(feature = "diesel-mysql")]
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
