//! The benchmarks, written once and expanded for each database.
//!
//! The counterpart of the SQLx suite, with the same tables and statements.

use diesel::{
    QueryableByName,
    sql_types::{BigInt, Double, Text},
};

// -------------------- Native rows --------------------
//
// The fields are only ever written: reading them would measure the benchmark.

#[derive(QueryableByName)]
#[allow(dead_code)]
pub struct One {
    #[diesel(sql_type = BigInt)]
    pub id: i64,
}

#[derive(QueryableByName)]
#[allow(dead_code)]
pub struct Narrow {
    #[diesel(sql_type = BigInt)]
    pub id: i64,
    #[diesel(sql_type = Text)]
    pub name: String,
    #[diesel(sql_type = Double)]
    pub score: f64,
}

#[derive(QueryableByName)]
#[allow(dead_code)]
pub struct Wide {
    #[diesel(sql_type = BigInt)]
    pub i1: i64,
    #[diesel(sql_type = BigInt)]
    pub i2: i64,
    #[diesel(sql_type = BigInt)]
    pub i3: i64,
    #[diesel(sql_type = BigInt)]
    pub i4: i64,
    #[diesel(sql_type = BigInt)]
    pub i5: i64,
    #[diesel(sql_type = BigInt)]
    pub i6: i64,
    #[diesel(sql_type = BigInt)]
    pub i7: i64,
    #[diesel(sql_type = BigInt)]
    pub i8: i64,
    #[diesel(sql_type = BigInt)]
    pub i9: i64,
    #[diesel(sql_type = BigInt)]
    pub i10: i64,
    #[diesel(sql_type = Text)]
    pub t1: String,
    #[diesel(sql_type = Text)]
    pub t2: String,
    #[diesel(sql_type = Text)]
    pub t3: String,
    #[diesel(sql_type = Text)]
    pub t4: String,
    #[diesel(sql_type = Text)]
    pub t5: String,
    #[diesel(sql_type = Text)]
    pub t6: String,
    #[diesel(sql_type = Text)]
    pub t7: String,
    #[diesel(sql_type = Text)]
    pub t8: String,
    #[diesel(sql_type = Text)]
    pub t9: String,
    #[diesel(sql_type = Text)]
    pub t10: String,
}

// -------------------- Benchmarks --------------------

/// Defines the benchmarks of one database. Native queries go through
/// `sql_query`, as the adapter's own do.
macro_rules! diesel_benches {
    ($name:literal, $Connection:ty, $Pool:ty, $Backend:ty, $one:literal, $placeholder:expr) => {
        use std::hint::black_box;

        use ::diesel::{
            sql_query,
            sql_types::{BigInt, Binary, Text},
        };
        use ::diesel_async::{RunQueryDsl, pooled_connection::AsyncDieselConnectionManager};
        use criterion::{BenchmarkId, Criterion, Throughput};
        use tokio::runtime::Runtime;
        use unidatabase::*;

        use crate::{
            sql::{self, Placeholder, ROWS},
            suite::{Narrow, One, Wide},
        };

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

        /// `diesel_async::AsyncConnection` is not imported, because its
        /// `transaction` would be ambiguous with Unidatabase's.
        async fn connect(url: &str) -> $Connection {
            <$Connection as ::diesel_async::AsyncConnection>::establish(url)
                .await
                .expect("connect")
        }

        async fn execute(db: &mut $Connection, sql: &str) {
            sql_query(sql)
                .execute(db)
                .await
                .unwrap_or_else(|error| panic!("{sql}: {error}"));
        }

        /// A native query with `count` integer parameters.
        fn bound(
            sql: &str,
            count: usize,
        ) -> ::diesel::query_builder::BoxedSqlQuery<
            '_,
            $Backend,
            ::diesel::query_builder::SqlQuery,
        > {
            let mut query = sql_query(sql).into_boxed::<$Backend>();
            for _ in 0..count {
                query = query.bind::<BigInt, _>(black_box(1_i64));
            }
            query
        }

        // -------------------- Rows --------------------

        fn fetch_narrow(c: &mut Criterion, runtime: &Runtime, db: &mut $Connection) {
            let mut group = c.benchmark_group(concat!("diesel/", $name, "/fetch_narrow"));

            for count in ROWS {
                let sql = format!("SELECT id, name, score FROM narrow LIMIT {count}");
                group.throughput(Throughput::Elements(count as u64));

                pair!(group, count, runtime,
                    native {
                        sql_query(&sql).load::<Narrow>(&mut *db).await.unwrap()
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

        /// Twenty columns: native Diesel into a struct, Unidatabase as `DynamicRow`.
        fn fetch_wide(c: &mut Criterion, runtime: &Runtime, db: &mut $Connection) {
            let mut group = c.benchmark_group(concat!("diesel/", $name, "/fetch_wide"));

            for count in ROWS {
                let sql = format!("SELECT * FROM wide LIMIT {count}");
                group.throughput(Throughput::Elements(count as u64));

                pair!(group, count, runtime,
                    native {
                        sql_query(&sql).load::<Wide>(&mut *db).await.unwrap()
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
            let mut group = c.benchmark_group(concat!("diesel/", $name, "/lookup"));

            for count in [0, 1, 5, 50] {
                let sql = sql::lookup(count, PLACEHOLDER);

                pair!(group, count, runtime,
                    native {
                        bound(&sql, count).load::<One>(&mut *db).await.unwrap()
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
            let mut group = c.benchmark_group(concat!("diesel/", $name, "/insert"));

            for count in [0, 5, 50] {
                let sql = sql::insert(count, PLACEHOLDER);

                // Each side starts with an empty table.
                runtime.block_on(execute(db, "DELETE FROM params"));
                group.bench_function(BenchmarkId::new("native", count), |b| {
                    b.iter(|| {
                        runtime.block_on(async {
                            bound(&sql, count).execute(&mut *db).await.unwrap()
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
            let mut group = c.benchmark_group(concat!("diesel/", $name, "/large_parameter"));
            // The same two statements as the SQLx benchmarks.
            let text_sql = format!("SELECT LENGTH({}) /* text */", PLACEHOLDER(1));
            let bytes_sql = format!("SELECT LENGTH({}) /* bytes */", PLACEHOLDER(1));

            for size in [1_024, 65_536] {
                let text = "x".repeat(size);
                group.throughput(Throughput::Bytes(size as u64));

                pair!(group, format!("text_{size}"), runtime,
                    native {
                        sql_query(&text_sql)
                            .bind::<Text, _>(text.clone())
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
                        sql_query(&bytes_sql)
                            .bind::<Binary, _>(bytes.clone())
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
            let mut group = c.benchmark_group(concat!("diesel/", $name, "/transaction"));
            let sql = sql::insert(5, PLACEHOLDER);

            runtime.block_on(execute(db, "DELETE FROM params"));
            group.bench_function(BenchmarkId::new("native", "10_inserts"), |b| {
                b.iter(|| {
                    runtime.block_on(async {
                        let sql = sql.clone();
                        ::diesel_async::AsyncConnection::transaction::<
                            _,
                            ::diesel::result::Error,
                            _,
                        >(db, async move |tx| {
                                for _ in 0..10 {
                                    bound(&sql, 5).execute(tx).await?;
                                }
                                Ok(())
                        })
                        .await
                        .unwrap()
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
            let mut group = c.benchmark_group(concat!("diesel/", $name, "/pool"));

            pair!(group, "acquire_and_query", runtime,
                native {
                    let mut db = pool.get().await.unwrap();
                    sql_query($one).load::<One>(&mut db).await.unwrap()
                },
                unidatabase {
                    let mut db = Poolable::acquire(pool).await.unwrap();
                    db.execute_search::<(i64,)>($one).await.unwrap()
                }
            );

            group.finish();
        }

        // -------------------- Setup --------------------

        pub fn run(c: &mut Criterion, runtime: &Runtime, url: &str) {
            let (mut db, connections) = runtime.block_on(async {
                let mut db = connect(url).await;
                for statement in sql::schema() {
                    execute(&mut db, &statement).await;
                }

                let manager = AsyncDieselConnectionManager::<$Connection>::new(url);
                let connections = <$Pool>::builder(manager)
                    .max_size(1)
                    .build()
                    .expect("build the pool");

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
