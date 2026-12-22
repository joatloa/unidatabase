//! MySQL microbenchmarks comparing native driver calls with Unidatabase.
//!
//! Run with:
//! `cargo bench --bench mysql --features sqlx-mysql,diesel-mysql`
//!
//! Set `MYSQL_URL` to override the default Docker Compose URL.
//! Database setup is performed outside timed iterations. Pool acquisition is
//! included in execution timings.

// -------------------- Imports --------------------

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use diesel::{
    QueryableByName,
    sql_types::{BigInt, Integer, Text, Unsigned},
};
use diesel_async::{
    RunQueryDsl as _,
    pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool as DieselPool},
};
use sqlx::mysql::MySqlPoolOptions;
use tokio::runtime::Runtime;
use unidatabase::{
    adapters::{
        diesel::{DieselMySqlPool, DieselMySqlRawConnection},
        sqlx::SqlxMySqlPool,
    },
    capabilities::Insertable,
};
use uniquery::{
    builder::InsertQueryBuilder,
    node::{InsertQueryNode, value::val},
};

// -------------------- Benchmark data --------------------

#[derive(QueryableByName)]
struct InsertId {
    #[diesel(sql_type = Unsigned<BigInt>)]
    id: u64,
}

// -------------------- Uniquery nodes --------------------

fn insert_node() -> InsertQueryNode {
    InsertQueryBuilder::into("bench_insert_items")
        .columns(["name", "age"])
        .values_row([val("criterion"), val(30_i64)])
        .into_inner()
}

// -------------------- Database setup --------------------

async fn setup_sqlx(url: &str) -> SqlxMySqlPool {
    // ----- Create pool
    let pool: SqlxMySqlPool = MySqlPoolOptions::new()
        .max_connections(1)
        .min_connections(1)
        .connect(url)
        .await
        .unwrap();

    // ----- Initialize schema
    sqlx::query("DROP TABLE IF EXISTS bench_insert_items")
        .execute(&pool)
        .await
        .unwrap();

    sqlx::query(
        "CREATE TABLE bench_insert_items (
            id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
            name TEXT NOT NULL,
            age INT NOT NULL
        )",
    )
    .execute(&pool)
    .await
    .unwrap();

    pool
}

async fn setup_diesel(url: &str) -> DieselMySqlPool {
    // ----- Create pool
    let manager = AsyncDieselConnectionManager::<DieselMySqlRawConnection>::new(url);

    let pool: DieselMySqlPool = DieselPool::builder(manager).max_size(1).build().unwrap();

    // ----- Initialize schema
    let mut connection = pool.get().await.unwrap();

    diesel::sql_query("DROP TABLE IF EXISTS bench_insert_items")
        .execute(&mut connection)
        .await
        .unwrap();

    diesel::sql_query(
        "CREATE TABLE bench_insert_items (
            id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
            name TEXT NOT NULL,
            age INT NOT NULL
        )",
    )
    .execute(&mut connection)
    .await
    .unwrap();

    pool
}

// -------------------- Insert benchmarks --------------------

fn inserts(c: &mut Criterion) {
    // ----- Initialize runtime and database connections
    let runtime = Runtime::new().unwrap();

    let url = std::env::var("MYSQL_URL")
        .unwrap_or_else(|_| "mysql://root:1234@127.0.0.1:13306/unidatabase_test".into());

    let sqlx_pool = runtime.block_on(setup_sqlx(&url));
    let diesel_pool = runtime.block_on(setup_diesel(&url));

    // ----- Register benchmarks
    let mut group = c.benchmark_group("insert/mysql");

    group.bench_function("sqlx_native", |b| {
        b.to_async(&runtime).iter(|| {
            let pool = sqlx_pool.clone();

            async move {
                let result =
                    sqlx::query("INSERT INTO bench_insert_items (name, age) VALUES (?, ?)")
                        .bind("criterion")
                        .bind(30_i32)
                        .execute(&pool)
                        .await
                        .unwrap();

                black_box((result.rows_affected(), result.last_insert_id()));
            }
        })
    });

    group.bench_function("unidatabase_sqlx", |b| {
        b.to_async(&runtime).iter(|| {
            let mut adapter = sqlx_pool.clone();

            async move {
                black_box(adapter.insert(insert_node()).await.unwrap());
            }
        })
    });

    group.bench_function("diesel_native", |b| {
        b.to_async(&runtime).iter(|| {
            let pool = diesel_pool.clone();

            async move {
                let mut connection = pool.get().await.unwrap();

                let rows_affected =
                    diesel::sql_query("INSERT INTO bench_insert_items (name, age) VALUES (?, ?)")
                        .bind::<Text, _>("criterion")
                        .bind::<Integer, _>(30_i32)
                        .execute(&mut connection)
                        .await
                        .unwrap() as u64;

                // Match the Diesel adapter, which performs this second query.
                let id = diesel::sql_query("SELECT LAST_INSERT_ID() AS id")
                    .get_result::<InsertId>(&mut connection)
                    .await
                    .unwrap()
                    .id;

                black_box((rows_affected, (id != 0).then_some(id)));
            }
        })
    });

    group.bench_function("unidatabase_diesel", |b| {
        b.to_async(&runtime).iter(|| {
            let mut adapter = diesel_pool.clone();

            async move {
                black_box(adapter.insert(insert_node()).await.unwrap());
            }
        })
    });

    group.finish();
}

// -------------------- Criterion configuration --------------------

criterion_group!(benches, inserts);

criterion_main!(benches);
