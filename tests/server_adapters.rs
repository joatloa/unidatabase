//! Shared smoke tests for the PostgreSQL and MySQL adapters.
//!
//! Set the adapter-specific URL environment variable to run a backend's tests.
//! In CI (`CI` is set), missing URLs are treated as configuration errors.

/// Pools are built with each library directly: the crate only implements the
/// capability traits, it does not construct databases.
mod support {
    #[cfg(feature = "sqlx-postgres")]
    pub async fn sqlx_postgres(url: &str) -> unidatabase::adapters::sqlx::SqlxPostgresPool {
        sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect(url)
            .await
            .expect("connect to test database")
    }

    #[cfg(feature = "sqlx-mysql")]
    pub async fn sqlx_mysql(url: &str) -> unidatabase::adapters::sqlx::SqlxMySqlPool {
        sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(2)
            .connect(url)
            .await
            .expect("connect to test database")
    }

    #[cfg(feature = "diesel-postgres")]
    pub async fn diesel_postgres(url: &str) -> unidatabase::adapters::diesel::DieselPostgresPool {
        use diesel_async::pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool};
        use unidatabase::adapters::diesel::DieselPostgresRawConnection;

        let manager = AsyncDieselConnectionManager::<DieselPostgresRawConnection>::new(url);
        Pool::builder(manager).max_size(2).build().unwrap()
    }

    #[cfg(feature = "diesel-mysql")]
    pub async fn diesel_mysql(url: &str) -> unidatabase::adapters::diesel::DieselMySqlPool {
        use diesel_async::pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool};
        use unidatabase::adapters::diesel::DieselMySqlRawConnection;

        let manager = AsyncDieselConnectionManager::<DieselMySqlRawConnection>::new(url);
        Pool::builder(manager).max_size(2).build().unwrap()
    }
}

macro_rules! server_adapter_tests {
    (
        $module:ident,
        $feature:literal,
        $pool:ty,
        $error:ty,
        $connect:ident,
        $url_env:literal,
        $table:literal,
        $table_ddl:literal
    ) => {
        #[cfg(feature = $feature)]
        mod $module {
            use super::support::$connect;
            use unidatabase::{
                Transactionable,
                capabilities::{Insertable, RawExecutable, Searchable},
            };
            use uniquery::{
                builder::{InsertQueryBuilder, SelectQueryBuilder},
                node::value::val,
            };

            async fn pool() -> Option<$pool> {
                let url = match std::env::var($url_env) {
                    Ok(url) => url,
                    Err(_) if std::env::var_os("CI").is_some() => {
                        panic!("{} must be set in CI", $url_env)
                    }
                    Err(_) => {
                        eprintln!(
                            "skipping {} tests: {} is not set",
                            stringify!($module),
                            $url_env
                        );
                        return None;
                    }
                };

                Some($connect(&url).await)
            }

            fn insert_node() -> uniquery::node::query::InsertQueryNode {
                InsertQueryBuilder::into($table)
                    .columns(["label"])
                    .values_row([val("hello")])
                    .into_operation_node()
            }

            fn select_node() -> uniquery::node::query::SelectQueryNode {
                SelectQueryBuilder::new()
                    .select_all()
                    .from($table)
                    .into_operation_node()
            }

            #[tokio::test]
            async fn query_and_transaction_smoke_test() {
                let Some(mut db) = pool().await else {
                    return;
                };

                db.execute_raw(concat!("DROP TABLE IF EXISTS ", $table))
                    .await
                    .unwrap();

                db.execute_raw($table_ddl).await.unwrap();

                let inserted = db.insert(insert_node()).await.unwrap();
                assert_eq!(inserted.rows_affected, 1);

                let rows = db.search(select_node()).await.unwrap();
                assert_eq!(rows.len(), 1);

                db.transaction(|tx| {
                    Box::pin(async move {
                        tx.insert(insert_node()).await?;
                        Ok::<_, $error>(())
                    })
                })
                .await
                .unwrap();

                assert_eq!(db.search(select_node()).await.unwrap().len(), 2);

                db.execute_raw(concat!("DROP TABLE ", $table))
                    .await
                    .unwrap();
            }
        }
    };
}

server_adapter_tests!(
    sqlx_postgres,
    "sqlx-postgres",
    unidatabase::adapters::sqlx::SqlxPostgresPool,
    unidatabase::adapters::sqlx::SqlxPostgresError,
    sqlx_postgres,
    "SQLX_POSTGRES_URL",
    "unidatabase_sqlx_postgres_smoke",
    "CREATE TABLE unidatabase_sqlx_postgres_smoke (id BIGSERIAL PRIMARY KEY, label TEXT NOT NULL)"
);

server_adapter_tests!(
    sqlx_mysql,
    "sqlx-mysql",
    unidatabase::adapters::sqlx::SqlxMySqlPool,
    unidatabase::adapters::sqlx::SqlxMySqlError,
    sqlx_mysql,
    "SQLX_MYSQL_URL",
    "unidatabase_sqlx_mysql_smoke",
    "CREATE TABLE unidatabase_sqlx_mysql_smoke (id BIGINT AUTO_INCREMENT PRIMARY KEY, label TEXT NOT NULL)"
);

server_adapter_tests!(
    diesel_postgres,
    "diesel-postgres",
    unidatabase::adapters::diesel::DieselPostgresPool,
    unidatabase::adapters::diesel::DieselPostgresError,
    diesel_postgres,
    "DIESEL_POSTGRES_URL",
    "unidatabase_diesel_postgres_smoke",
    "CREATE TABLE unidatabase_diesel_postgres_smoke (id BIGSERIAL PRIMARY KEY, label TEXT NOT NULL)"
);

server_adapter_tests!(
    diesel_mysql,
    "diesel-mysql",
    unidatabase::adapters::diesel::DieselMySqlPool,
    unidatabase::adapters::diesel::DieselMySqlError,
    diesel_mysql,
    "DIESEL_MYSQL_URL",
    "unidatabase_diesel_mysql_smoke",
    "CREATE TABLE unidatabase_diesel_mysql_smoke (id BIGINT AUTO_INCREMENT PRIMARY KEY, label TEXT NOT NULL)"
);
