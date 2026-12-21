//! SQLite microbenchmarks comparing native driver calls with Unidatabase.
//!
//! Run with:
//! `cargo bench --bench sqlite --features sqlx-sqlite,diesel-sqlite`
//!
//! The benchmarks use in-memory SQLite databases. Database setup is performed
//! outside timed iterations. Pool acquisition is included in execution timings.
//! Uniquery compilation is measured separately from database execution.

// -------------------- Imports --------------------

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use diesel::sql_types::{Integer, Text};
use diesel_async::{
    RunQueryDsl as _,
    pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool as DieselPool},
};
use sqlx::sqlite::SqlitePoolOptions;
use tokio::runtime::Runtime;
use unidatabase::{
    adapters::{
        diesel::{DieselSqlitePool, DieselSqliteRawConnection},
        sqlx::SqlxSqlitePool,
    },
    capabilities::{Insertable, RawExecutable, Searchable},
};
use uniquery::{
    builder::{InsertQueryBuilder, SelectQueryBuilder},
    compiler::{SqlCompiler, SqliteDialect},
    node::{expression::Operator, reference::col, value::val},
};

// -------------------- Benchmark data --------------------

#[allow(unused)]
#[derive(diesel::QueryableByName)]
struct BenchRow {
    #[diesel(sql_type = Integer)]
    id: i32,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Integer)]
    age: i32,
}

// -------------------- Uniquery nodes --------------------

fn insert_node() -> uniquery::node::query::InsertQueryNode {
    InsertQueryBuilder::into("bench_items")
        .columns(["name", "age"])
        .values_row([val("criterion"), val(30_i64)])
        .into_operation_node()
}

fn select_node() -> uniquery::node::query::SelectQueryNode {
    SelectQueryBuilder::new()
        .select_many(["id", "name", "age"])
        .from("bench_items")
        .where_compare(col("id"), Operator::Eq, val(1_i64))
        .into_operation_node()
}

// -------------------- Database setup --------------------

async fn setup_sqlx() -> SqlxSqlitePool {
    // ----- Create pool
    let pool: SqlxSqlitePool = SqlitePoolOptions::new()
        .max_connections(1)
        .min_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();

    // ----- Initialize schema
    for sql in [
        "CREATE TABLE bench_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, age INTEGER NOT NULL)",
        "CREATE TABLE bench_counter (value INTEGER NOT NULL)",
        "INSERT INTO bench_counter (value) VALUES (0)",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }

    pool
}

async fn setup_diesel() -> DieselSqlitePool {
    // ----- Create pool
    let manager = AsyncDieselConnectionManager::<DieselSqliteRawConnection>::new(":memory:");

    let pool: DieselSqlitePool = DieselPool::builder(manager).max_size(1).build().unwrap();

    // ----- Initialize schema
    let mut connection = pool.get().await.unwrap();

    for sql in [
        "CREATE TABLE bench_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, age INTEGER NOT NULL)",
        "CREATE TABLE bench_counter (value INTEGER NOT NULL)",
        "INSERT INTO bench_counter (value) VALUES (0)",
    ] {
        diesel::sql_query(sql)
            .execute(&mut connection)
            .await
            .unwrap();
    }

    pool
}

// -------------------- Compilation benchmarks --------------------

fn compilation(c: &mut Criterion) {
    // ----- Prepare benchmark input
    let node = select_node();

    // ----- Register benchmark
    c.bench_function("compilation/sqlite_select_node", |b| {
        b.iter(|| {
            let mut dialect = SqliteDialect::default();
            let operation: uniquery::node::OperationNode = node.clone().into();

            black_box(dialect.compile_query(black_box(&operation)).unwrap())
        })
    });
}

// -------------------- Raw execution benchmarks --------------------

fn raw_execution(c: &mut Criterion) {
    // ----- Initialize runtime and database connections
    let runtime = Runtime::new().unwrap();

    let sqlx_pool = runtime.block_on(setup_sqlx());
    let diesel_pool = runtime.block_on(setup_diesel());

    // ----- Register benchmarks
    let mut group = c.benchmark_group("raw_execution/sqlite");

    group.bench_function("sqlx_native", |b| {
        b.to_async(&runtime).iter(|| {
            let pool = sqlx_pool.clone();

            async move {
                sqlx::query("UPDATE bench_counter SET value = value + 1")
                    .execute(&pool)
                    .await
                    .unwrap();
            }
        })
    });

    group.bench_function("unidatabase_sqlx", |b| {
        b.to_async(&runtime).iter(|| {
            let mut adapter = sqlx_pool.clone();

            async move {
                adapter
                    .execute_raw("UPDATE bench_counter SET value = value + 1")
                    .await
                    .unwrap();
            }
        })
    });

    group.bench_function("diesel_native", |b| {
        b.to_async(&runtime).iter(|| {
            let pool = diesel_pool.clone();

            async move {
                let mut connection = pool.get().await.unwrap();

                diesel::sql_query("UPDATE bench_counter SET value = value + 1")
                    .execute(&mut connection)
                    .await
                    .unwrap();
            }
        })
    });

    group.bench_function("unidatabase_diesel", |b| {
        b.to_async(&runtime).iter(|| {
            let mut adapter = diesel_pool.clone();

            async move {
                adapter
                    .execute_raw("UPDATE bench_counter SET value = value + 1")
                    .await
                    .unwrap();
            }
        })
    });

    group.finish();
}

// -------------------- Insert benchmarks --------------------

fn inserts(c: &mut Criterion) {
    // ----- Initialize runtime and database connections
    let runtime = Runtime::new().unwrap();

    let sqlx_pool = runtime.block_on(setup_sqlx());
    let diesel_pool = runtime.block_on(setup_diesel());

    // ----- Register benchmarks
    let mut group = c.benchmark_group("insert/sqlite");

    group.bench_function("sqlx_native", |b| {
        b.to_async(&runtime).iter(|| {
            let pool = sqlx_pool.clone();

            async move {
                sqlx::query("INSERT INTO bench_items (name, age) VALUES (?, ?)")
                    .bind("criterion")
                    .bind(30_i64)
                    .execute(&pool)
                    .await
                    .unwrap();
            }
        })
    });

    group.bench_function("unidatabase_sqlx", |b| {
        b.to_async(&runtime).iter(|| {
            let mut adapter = sqlx_pool.clone();

            async move {
                adapter.insert(insert_node()).await.unwrap();
            }
        })
    });

    group.bench_function("diesel_native", |b| {
        b.to_async(&runtime).iter(|| {
            let pool = diesel_pool.clone();

            async move {
                let mut connection = pool.get().await.unwrap();

                diesel::sql_query("INSERT INTO bench_items (name, age) VALUES (?, ?)")
                    .bind::<Text, _>("criterion")
                    .bind::<Integer, _>(30_i32)
                    .execute(&mut connection)
                    .await
                    .unwrap();
            }
        })
    });

    group.bench_function("unidatabase_diesel", |b| {
        b.to_async(&runtime).iter(|| {
            let mut adapter = diesel_pool.clone();

            async move {
                adapter.insert(insert_node()).await.unwrap();
            }
        })
    });

    group.finish();
}

// -------------------- Search benchmarks --------------------

fn searches(c: &mut Criterion) {
    // ----- Initialize runtime and database connections
    let runtime = Runtime::new().unwrap();

    let sqlx_pool = runtime.block_on(setup_sqlx());
    let diesel_pool = runtime.block_on(setup_diesel());

    // ----- Seed benchmark data
    runtime.block_on(async {
        sqlx::query("INSERT INTO bench_items (name, age) VALUES ('criterion', 30)")
            .execute(&sqlx_pool)
            .await
            .unwrap();

        let mut connection = diesel_pool.get().await.unwrap();

        diesel::sql_query("INSERT INTO bench_items (name, age) VALUES ('criterion', 30)")
            .execute(&mut connection)
            .await
            .unwrap();
    });

    // ----- Register benchmarks
    let mut group = c.benchmark_group("search/sqlite");

    group.bench_function("sqlx_native", |b| {
        b.to_async(&runtime).iter(|| {
            let pool = sqlx_pool.clone();

            async move {
                let rows = sqlx::query("SELECT id, name, age FROM bench_items WHERE id = ?")
                    .bind(1_i64)
                    .fetch_all(&pool)
                    .await
                    .unwrap();

                black_box(rows);
            }
        })
    });

    group.bench_function("unidatabase_sqlx", |b| {
        b.to_async(&runtime).iter(|| {
            let mut adapter = sqlx_pool.clone();

            async move {
                black_box(adapter.search(select_node()).await.unwrap());
            }
        })
    });

    group.bench_function("diesel_native", |b| {
        b.to_async(&runtime).iter(|| {
            let pool = diesel_pool.clone();

            async move {
                let mut connection = pool.get().await.unwrap();

                let rows = diesel::sql_query("SELECT id, name, age FROM bench_items WHERE id = ?")
                    .bind::<Integer, _>(1_i32)
                    .load::<BenchRow>(&mut connection)
                    .await
                    .unwrap();

                black_box(rows);
            }
        })
    });

    group.bench_function("unidatabase_diesel", |b| {
        b.to_async(&runtime).iter(|| {
            let mut adapter = diesel_pool.clone();

            async move {
                black_box(adapter.search(select_node()).await.unwrap());
            }
        })
    });

    group.finish();
}

// -------------------- Criterion configuration --------------------

criterion_group!(benches, compilation, raw_execution, inserts, searches);

criterion_main!(benches);
