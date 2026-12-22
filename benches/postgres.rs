//! PostgreSQL microbenchmarks comparing native driver calls with Unidatabase.
//!
//! Run with:
//! `cargo bench --bench postgres --features sqlx-postgres,diesel-postgres`
//!
//! Set `POSTGRES_URL` to override the default Docker Compose URL.
//! Database setup is performed outside timed iterations. Pool acquisition is
//! included in execution timings.

// -------------------- Imports --------------------

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use diesel::sql_types::{Integer, Text};
use diesel_async::{
    RunQueryDsl as _,
    pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool as DieselPool},
};
use sqlx::postgres::PgPoolOptions;
use tokio::runtime::Runtime;
use unidatabase::{
    adapters::{
        diesel::{DieselPostgresPool, DieselPostgresRawConnection},
        sqlx::SqlxPostgresPool,
    },
    capabilities::Insertable,
};
use uniquery::{
    builder::InsertQueryBuilder,
    node::{InsertQueryNode, value::val},
};

// -------------------- Uniquery nodes --------------------

fn insert_node() -> InsertQueryNode {
    InsertQueryBuilder::into("bench_insert_items")
        .columns(["name", "age"])
        .values_row([val("criterion"), val(30_i64)])
        .into_inner()
}

// -------------------- Database setup --------------------

async fn setup_sqlx(url: &str) -> SqlxPostgresPool {
    // ----- Create pool
    let pool: SqlxPostgresPool = PgPoolOptions::new()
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
            id BIGSERIAL PRIMARY KEY,
            name TEXT NOT NULL,
            age INT NOT NULL
        )",
    )
    .execute(&pool)
    .await
    .unwrap();

    pool
}

async fn setup_diesel(url: &str) -> DieselPostgresPool {
    // ----- Create pool
    let manager = AsyncDieselConnectionManager::<DieselPostgresRawConnection>::new(url);

    let pool: DieselPostgresPool = DieselPool::builder(manager).max_size(1).build().unwrap();

    // ----- Initialize schema
    let mut connection = pool.get().await.unwrap();

    diesel::sql_query("DROP TABLE IF EXISTS bench_insert_items")
        .execute(&mut connection)
        .await
        .unwrap();

    diesel::sql_query(
        "CREATE TABLE bench_insert_items (
            id BIGSERIAL PRIMARY KEY,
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

    let url = std::env::var("POSTGRES_URL")
        .unwrap_or_else(|_| "postgres://postgres:1234@127.0.0.1:15432/unidatabase_test".into());

    let sqlx_pool = runtime.block_on(setup_sqlx(&url));
    let diesel_pool = runtime.block_on(setup_diesel(&url));

    // ----- Register benchmarks
    let mut group = c.benchmark_group("insert/postgres");

    // PostgreSQL ID retrieval is intentionally not included:
    // both adapters currently return None because InsertQueryNode
    // has no returning-column metadata.

    group.bench_function("sqlx_native", |b| {
        b.to_async(&runtime).iter(|| {
            let pool = sqlx_pool.clone();

            async move {
                let result =
                    sqlx::query("INSERT INTO bench_insert_items (name, age) VALUES ($1, $2)")
                        .bind("criterion")
                        .bind(30_i32)
                        .execute(&pool)
                        .await
                        .unwrap();

                black_box((result.rows_affected(), Option::<i64>::None));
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
                    diesel::sql_query("INSERT INTO bench_insert_items (name, age) VALUES ($1, $2)")
                        .bind::<Text, _>("criterion")
                        .bind::<Integer, _>(30_i32)
                        .execute(&mut connection)
                        .await
                        .unwrap() as u64;

                black_box((rows_affected, Option::<i64>::None));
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
