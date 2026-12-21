//! The same behavioural suite, run against every SQLite adapter.

/// Pools are built with each library directly: the crate only implements the
/// capability traits, it does not construct databases.
mod support {
    #[cfg(feature = "sqlx-sqlite")]
    pub async fn sqlx_memory_pool() -> unidatabase::adapters::sqlx::SqlxSqlitePool {
        sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .min_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect("sqlite::memory:")
            .await
            .unwrap()
    }

    #[cfg(feature = "diesel-sqlite")]
    pub async fn diesel_memory_pool() -> unidatabase::adapters::diesel::DieselSqlitePool {
        use diesel_async::pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool};
        use unidatabase::adapters::diesel::DieselSqliteRawConnection;

        let manager = AsyncDieselConnectionManager::<DieselSqliteRawConnection>::new(":memory:");
        Pool::builder(manager).max_size(1).build().unwrap()
    }
}

macro_rules! sqlite_adapter_tests {
    ($module:ident, $feature:literal, $pool:ty, $error:ty, $make_pool:ident, $adapter:expr) => {
        #[cfg(feature = $feature)]
        mod $module {
            use super::support::$make_pool;
            use unidatabase::{
                Adapter, Backend, DatabaseValue, Dialect, ErrorKind, Poolable, Transactionable,
                capabilities::{Insertable, RawExecutable, Searchable},
            };
            use uniquery::{
                builder::{InsertQueryBuilder, SelectQueryBuilder},
                node::{expression::Operator, reference::col, value::val},
            };

            type Pool = $pool;
            type Error = $error;

            #[tokio::test]
            async fn backend_identity_is_exposed_by_pool_connection_and_transaction() {
                assert_eq!(<Pool as Backend>::ADAPTER, $adapter);
                assert_eq!(<Pool as Backend>::DIALECT, Dialect::Sqlite);

                let pool: Pool = $make_pool().await;
                let connection = pool.acquire().await.unwrap();
                assert_eq!(
                    <<Pool as Poolable>::Connection as Backend>::ADAPTER,
                    $adapter
                );
                assert_eq!(
                    <<Pool as Poolable>::Connection as Backend>::DIALECT,
                    Dialect::Sqlite
                );

                fn assert_backend<T: Backend>() {}
                assert_backend::<<Pool as Transactionable>::Transaction>();
                assert_eq!(
                    <<Pool as Transactionable>::Transaction as Backend>::ADAPTER,
                    $adapter
                );
                assert_eq!(
                    <<Pool as Transactionable>::Transaction as Backend>::DIALECT,
                    Dialect::Sqlite
                );
                drop(connection);
            }

            async fn events_pool() -> Pool {
                let mut pool: Pool = $make_pool().await;
                pool.execute_raw(
                    "CREATE TABLE events (id INTEGER PRIMARY KEY, label TEXT NOT NULL)",
                )
                .await
                .unwrap();
                pool
            }

            fn insert_event(label: &str) -> uniquery::node::query::InsertQueryNode {
                InsertQueryBuilder::into("events")
                    .columns(["label"])
                    .values_row([val(label)])
                    .into_operation_node()
            }

            fn select_events() -> uniquery::node::query::SelectQueryNode {
                SelectQueryBuilder::new()
                    .select_all()
                    .from("events")
                    .into_operation_node()
            }

            #[tokio::test]
            async fn insert_and_dynamic_select() {
                let mut pool: Pool = $make_pool().await;
                pool.execute_raw(
                    "CREATE TABLE users (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        name TEXT NOT NULL,
                        age INTEGER NOT NULL
                    )",
                )
                .await
                .unwrap();

                let insert = InsertQueryBuilder::into("users")
                    .columns(["name", "age"])
                    .values_row([val("Ada"), val(37_i64)])
                    .into_operation_node();

                let inserted = pool.insert(insert).await.unwrap();
                assert_eq!(inserted.rows_affected, 1);
                assert_eq!(inserted.last_insert_id, Some(1));

                let select = SelectQueryBuilder::new()
                    .select_many(["id", "name", "age"])
                    .from("users")
                    .where_compare(col("id"), Operator::Eq, val(1_i64))
                    .into_operation_node();

                let rows = pool.search(select).await.unwrap();

                assert_eq!(rows.len(), 1);
                assert_eq!(
                    rows[0].get("name"),
                    Some(&DatabaseValue::String("Ada".into()))
                );
                assert_eq!(rows[0].get("age"), Some(&DatabaseValue::Int(37)));
            }

            #[tokio::test]
            async fn float_round_trips_exactly() {
                let mut pool: Pool = $make_pool().await;
                pool.execute_raw("CREATE TABLE m (x REAL NOT NULL)")
                    .await
                    .unwrap();

                let insert = InsertQueryBuilder::into("m")
                    .columns(["x"])
                    .values_row([val(0.1_f64)])
                    .into_operation_node();

                pool.insert(insert).await.unwrap();

                let select = SelectQueryBuilder::new()
                    .select_all()
                    .from("m")
                    .into_operation_node();

                let rows = pool.search(select).await.unwrap();

                assert_eq!(rows[0].get("x"), Some(&DatabaseValue::Float(0.1)));
            }

            #[tokio::test]
            async fn transaction_rolls_back_and_keeps_callback_error() {
                let mut pool = events_pool().await;

                let outcome = pool
                    .transaction(|transaction| {
                        Box::pin(async move {
                            transaction.insert(insert_event("temporary")).await?;
                            Err::<(), _>(Error::UnsupportedValue("force rollback".into()))
                        })
                    })
                    .await;

                let error = outcome.unwrap_err();
                assert_eq!(error.kind(), ErrorKind::Unsupported);
                assert!(pool.search(select_events()).await.unwrap().is_empty());
            }

            #[tokio::test]
            async fn transaction_commits_on_ok() {
                let mut pool = events_pool().await;

                pool.transaction(|transaction| {
                    Box::pin(async move {
                        transaction.insert(insert_event("committed")).await?;
                        Ok(())
                    })
                })
                .await
                .unwrap();

                assert_eq!(pool.search(select_events()).await.unwrap().len(), 1);
            }

            #[tokio::test]
            async fn rejects_uniquery_immediate_values() {
                let mut pool = events_pool().await;

                let mut immediate = val(1_i64);
                immediate.immediate = Some(true);

                let select = SelectQueryBuilder::new()
                    .select_all()
                    .from("events")
                    .where_compare(col("id"), Operator::Eq, immediate)
                    .into_operation_node();

                let error = pool.search(select).await.unwrap_err();
                assert_eq!(error.kind(), ErrorKind::Unsupported);
            }
        }
    };
}

sqlite_adapter_tests!(
    sqlx,
    "sqlx-sqlite",
    unidatabase::adapters::sqlx::SqlxSqlitePool,
    unidatabase::adapters::sqlx::SqlxSqliteError,
    sqlx_memory_pool,
    Adapter::Sqlx
);

sqlite_adapter_tests!(
    diesel,
    "diesel-sqlite",
    unidatabase::adapters::diesel::DieselSqlitePool,
    unidatabase::adapters::diesel::DieselSqliteError,
    diesel_memory_pool,
    Adapter::Diesel
);
