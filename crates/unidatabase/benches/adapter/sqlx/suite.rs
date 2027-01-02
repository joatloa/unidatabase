//! The benchmarks, written once and expanded for each database.
//!
//! A macro rather than generic functions: the native side would otherwise need
//! most of SQLx's trait bounds spelled out.

#[cfg(any(feature = "sqlx-sqlite", feature = "sqlx-mysql"))]
pub use crate::sql::question_mark;
pub use crate::sql::{Placeholder, ROWS, insert, lookup, schema};

/// Defines the benchmarks of one database. Expects `sqlx` types by name.
macro_rules! sqlx_benches {
    ($name:literal, $Connection:ty, $Pool:ty, $PoolOptions:ty, $placeholder:expr) => {
        use std::hint::black_box;

        use ::sqlx::{Connection, Row};
        use criterion::{BenchmarkId, Criterion, Throughput};
        use tokio::runtime::Runtime;
        use unidatabase::*;

        use crate::suite::{self, Placeholder, ROWS};

        const PLACEHOLDER: Placeholder = $placeholder;

        /// Measures the two sides of one comparison.
        macro_rules! pair {
            ($group:ident, $parameter:expr, $runtime:ident,
             native $native:block, unidatabase $ours:block) => {
                $group.bench_function(BenchmarkId::new("native", $parameter), |b| {
                    b.iter(|| $runtime.block_on(async { $native }))
                });
                $group.bench_function(BenchmarkId::new("unidatabase", $parameter), |b| {
                    b.iter(|| $runtime.block_on(async { $ours }))
                });
            };
        }

        async fn execute(db: &mut $Connection, sql: &str) {
            ::sqlx::raw_sql(sql)
                .execute(db)
                .await
                .unwrap_or_else(|error| panic!("{sql}: {error}"));
        }

        // -------------------- Rows --------------------

        fn fetch_narrow(c: &mut Criterion, runtime: &Runtime, db: &mut $Connection) {
            let mut group = c.benchmark_group(concat!("sqlx/", $name, "/fetch_narrow"));

            for count in ROWS {
                let sql = format!("SELECT id, name, score FROM narrow LIMIT {count}");
                group.throughput(Throughput::Elements(count as u64));

                pair!(group, count, runtime,
                    native {
                        ::sqlx::query(&sql)
                            .fetch_all(&mut *db)
                            .await
                            .unwrap()
                            .into_iter()
                            .map(|row| -> (i64, String, f64) { (row.get(0), row.get(1), row.get(2)) })
                            .collect::<Vec<_>>()
                    },
                    unidatabase {
                        db.execute_search::<(i64, String, f64)>(sql.as_str())
                            .await
                            .unwrap()
                    }
                );
            }

            group.finish();
        }

        /// Twenty columns: native SQLx by index, Unidatabase as `DynamicRow`.
        fn fetch_wide(c: &mut Criterion, runtime: &Runtime, db: &mut $Connection) {
            let mut group = c.benchmark_group(concat!("sqlx/", $name, "/fetch_wide"));

            for count in ROWS {
                let sql = format!("SELECT * FROM wide LIMIT {count}");
                group.throughput(Throughput::Elements(count as u64));

                pair!(group, count, runtime,
                    native {
                        ::sqlx::query(&sql)
                            .fetch_all(&mut *db)
                            .await
                            .unwrap()
                            .into_iter()
                            .map(|row| {
                                let integers: [i64; 10] = std::array::from_fn(|i| row.get(i));
                                let texts: [String; 10] = std::array::from_fn(|i| row.get(i + 10));
                                (integers, texts)
                            })
                            .collect::<Vec<_>>()
                    },
                    unidatabase {
                        db.execute_search::<DynamicRow>(sql.as_str())
                            .await
                            .unwrap()
                    }
                );
            }

            group.finish();
        }

        // -------------------- Statements --------------------

        fn integers(count: usize) -> Vec<Value> {
            (0..count).map(|_| Value::Int(black_box(1))).collect()
        }

        fn lookup(c: &mut Criterion, runtime: &Runtime, db: &mut $Connection) {
            let mut group = c.benchmark_group(concat!("sqlx/", $name, "/lookup"));

            for count in [0, 1, 5, 50] {
                let sql = suite::lookup(count, PLACEHOLDER);

                pair!(group, count, runtime,
                    native {
                        let mut query = ::sqlx::query(&sql);
                        for _ in 0..count {
                            query = query.bind(black_box(1_i64));
                        }
                        query
                            .fetch_all(&mut *db)
                            .await
                            .unwrap()
                            .into_iter()
                            .map(|row| -> (i64,) { (row.get(0),) })
                            .collect::<Vec<_>>()
                    },
                    unidatabase {
                        db.execute_search::<(i64,)>((sql.as_str(), integers(count)))
                            .await
                            .unwrap()
                    }
                );
            }

            group.finish();
        }

        fn insert(c: &mut Criterion, runtime: &Runtime, db: &mut $Connection) {
            let mut group = c.benchmark_group(concat!("sqlx/", $name, "/insert"));

            for count in [0, 5, 50] {
                let sql = suite::insert(count, PLACEHOLDER);

                // Each side starts with an empty table.
                runtime.block_on(execute(db, "DELETE FROM params"));
                group.bench_function(BenchmarkId::new("native", count), |b| {
                    b.iter(|| {
                        runtime.block_on(async {
                            let mut query = ::sqlx::query(&sql);
                            for _ in 0..count {
                                query = query.bind(black_box(1_i64));
                            }
                            query.execute(&mut *db).await.unwrap()
                        })
                    })
                });

                runtime.block_on(execute(db, "DELETE FROM params"));
                group.bench_function(BenchmarkId::new("unidatabase", count), |b| {
                    b.iter(|| {
                        runtime.block_on(async {
                            db.execute_insert((sql.as_str(), integers(count)))
                                .await
                                .unwrap()
                        })
                    })
                });
            }

            group.finish();
        }

        /// Both sides clone the parameter, as a caller keeping it would.
        fn large_parameters(c: &mut Criterion, runtime: &Runtime, db: &mut $Connection) {
            let mut group = c.benchmark_group(concat!("sqlx/", $name, "/large_parameter"));
            // SQLx caches prepared statements by their text, and PostgreSQL fixes
            // the parameter type of each one, so every type needs its own text.
            let text_sql = format!("SELECT LENGTH({}) /* text */", PLACEHOLDER(1));
            let bytes_sql = format!("SELECT LENGTH({}) /* bytes */", PLACEHOLDER(1));

            for size in [1_024, 65_536] {
                let text = "x".repeat(size);
                group.throughput(Throughput::Bytes(size as u64));

                pair!(group, format!("text_{size}"), runtime,
                    native {
                        ::sqlx::query(&text_sql)
                            .bind(text.clone())
                            .execute(&mut *db)
                            .await
                            .unwrap()
                    },
                    unidatabase {
                        db.execute_sql((text_sql.as_str(), vec![Value::Text(text.clone())]))
                            .await
                            .unwrap()
                    }
                );

                let bytes = vec![7_u8; size];
                pair!(group, format!("bytes_{size}"), runtime,
                    native {
                        ::sqlx::query(&bytes_sql)
                            .bind(bytes.clone())
                            .execute(&mut *db)
                            .await
                            .unwrap()
                    },
                    unidatabase {
                        db.execute_sql((bytes_sql.as_str(), vec![Value::Bytes(bytes.clone())]))
                            .await
                            .unwrap()
                    }
                );
            }

            group.finish();
        }

        // -------------------- Composed --------------------

        fn transaction(c: &mut Criterion, runtime: &Runtime, db: &mut $Connection) {
            let mut group = c.benchmark_group(concat!("sqlx/", $name, "/transaction"));
            let sql = suite::insert(5, PLACEHOLDER);

            runtime.block_on(execute(db, "DELETE FROM params"));
            group.bench_function(BenchmarkId::new("native", "10_inserts"), |b| {
                b.iter(|| {
                    runtime.block_on(async {
                        let mut tx = db.begin().await.unwrap();
                        for _ in 0..10 {
                            let mut query = ::sqlx::query(&sql);
                            for _ in 0..5 {
                                query = query.bind(black_box(1_i64));
                            }
                            query.execute(&mut *tx).await.unwrap();
                        }
                        tx.commit().await.unwrap();
                    })
                })
            });

            runtime.block_on(execute(db, "DELETE FROM params"));
            group.bench_function(BenchmarkId::new("unidatabase", "10_inserts"), |b| {
                b.iter(|| {
                    runtime.block_on(async {
                        let sql = sql.clone();
                        let outcome: Result<(), <$Connection as Context>::Error> =
                            Transactionable::transaction(db, async move |tx| {
                                for _ in 0..10 {
                                    tx.execute_insert((sql.as_str(), integers(5))).await?;
                                }
                                Ok(())
                            })
                            .await;
                        outcome.unwrap()
                    })
                })
            });

            group.finish();
        }

        fn pool(c: &mut Criterion, runtime: &Runtime, pool: &$Pool) {
            let mut group = c.benchmark_group(concat!("sqlx/", $name, "/pool"));

            pair!(group, "acquire_and_query", runtime,
                native {
                    let mut db = pool.acquire().await.unwrap();
                    ::sqlx::query_as::<_, (i32,)>("SELECT 1")
                        .fetch_all(&mut *db)
                        .await
                        .unwrap()
                },
                unidatabase {
                    let mut db = Poolable::acquire(pool).await.unwrap();
                    db.execute_search::<(i32,)>("SELECT 1").await.unwrap()
                }
            );

            group.finish();
        }

        // -------------------- Setup --------------------

        pub fn run(c: &mut Criterion, runtime: &Runtime, url: &str) {
            let (mut db, connections) = runtime.block_on(async {
                let mut db = <$Connection>::connect(url).await.expect("connect");
                for statement in suite::schema() {
                    execute(&mut db, &statement).await;
                }

                let connections = <$PoolOptions>::new()
                    .max_connections(1)
                    .connect(url)
                    .await
                    .expect("connect the pool");

                (db, connections)
            });

            fetch_narrow(c, runtime, &mut db);
            fetch_wide(c, runtime, &mut db);
            lookup(c, runtime, &mut db);
            insert(c, runtime, &mut db);
            large_parameters(c, runtime, &mut db);
            transaction(c, runtime, &mut db);
            pool(c, runtime, &connections);
        }
    };
}
