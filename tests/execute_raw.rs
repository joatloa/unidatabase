//! Raw SQL smoke test, run against every bundled adapter.
//!
//! SQLite runs in memory. PostgreSQL and MySQL run when the adapter's URL
//! environment variable is set; in CI (`CI` is set) a missing URL is an error.

use unidatabase::{Transactionable, capabilities::RawExecutable};

// -------------------- Shared Test Logic --------------------

/// Checks `execute_raw` on a pool and inside committed and rolled back
/// transactions. `name` keeps each adapter's table separate on a shared server.
#[allow(unused)]
async fn raw_smoke<D>(mut db: D, name: &str)
where
    D: Transactionable + RawExecutable<Error = <D as Transactionable>::Error>,
    D::Transaction: RawExecutable<Error = <D as Transactionable>::Error>,
{
    let table = format!("unidatabase_{name}_raw_smoke");
    let insert = format!("INSERT INTO {table} (label) VALUES ('hello')");

    db.execute_raw(&format!("DROP TABLE IF EXISTS {table}"))
        .await
        .unwrap();
    db.execute_raw(&format!(
        "CREATE TABLE {table} (label VARCHAR(32) NOT NULL)"
    ))
    .await
    .unwrap();

    // Directly on the pool.
    assert_eq!(db.execute_raw(&insert).await.unwrap(), 1);

    // Committed: this row stays.
    let sql = insert.clone();
    db.transaction(|tx| Box::pin(async move { tx.execute_raw(&sql).await }))
        .await
        .unwrap();

    // Failed: the insert before the bad statement must be rolled back.
    let sql = insert.clone();
    let failed = db
        .transaction(|tx| {
            Box::pin(async move {
                tx.execute_raw(&sql).await?;
                tx.execute_raw("NOT VALID SQL").await
            })
        })
        .await;
    assert!(failed.is_err());

    // Only the first two rows are left.
    let deleted = db.execute_raw(&format!("DELETE FROM {table}")).await;
    assert_eq!(deleted.unwrap(), 2);

    db.execute_raw(&format!("DROP TABLE {table}"))
        .await
        .unwrap();
}

/// Reads a server URL. Returns `None` to skip the test locally; panics in CI.
#[cfg(any(
    feature = "sqlx-postgres",
    feature = "sqlx-mysql",
    feature = "diesel-postgres",
    feature = "diesel-mysql"
))]
fn server_url(var: &str) -> Option<String> {
    let url = std::env::var(var).ok();
    if url.is_none() {
        assert!(std::env::var_os("CI").is_none(), "{var} must be set in CI");
        eprintln!("skipping test: {var} is not set");
    }
    url
}

// -------------------- SQLx --------------------

#[cfg(feature = "sqlx-sqlite")]
#[tokio::test]
async fn sqlx_sqlite() {
    // One permanent connection, so the in-memory database survives.
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .min_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect("sqlite::memory:")
        .await
        .unwrap();

    raw_smoke(pool, "sqlx_sqlite").await;
}

#[cfg(feature = "sqlx-postgres")]
#[tokio::test]
async fn sqlx_postgres() {
    let Some(url) = server_url("SQLX_POSTGRES_URL") else {
        return;
    };
    let pool = sqlx::PgPool::connect(&url)
        .await
        .expect("connect to PostgreSQL test database");

    raw_smoke(pool, "sqlx_postgres").await;
}

#[cfg(feature = "sqlx-mysql")]
#[tokio::test]
async fn sqlx_mysql() {
    let Some(url) = server_url("SQLX_MYSQL_URL") else {
        return;
    };
    let pool = sqlx::MySqlPool::connect(&url)
        .await
        .expect("connect to MySQL test database");

    raw_smoke(pool, "sqlx_mysql").await;
}

// -------------------- Diesel Async --------------------

#[cfg(feature = "diesel-sqlite")]
#[tokio::test]
async fn diesel_sqlite() {
    use diesel_async::pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool};
    use unidatabase::adapters::diesel::DieselSqliteRawConnection;

    let manager = AsyncDieselConnectionManager::<DieselSqliteRawConnection>::new(":memory:");
    let pool = Pool::builder(manager).max_size(1).build().unwrap();

    raw_smoke(pool, "diesel_sqlite").await;
}

#[cfg(feature = "diesel-postgres")]
#[tokio::test]
async fn diesel_postgres() {
    use diesel_async::pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool};
    use unidatabase::adapters::diesel::DieselPostgresRawConnection;

    let Some(url) = server_url("DIESEL_POSTGRES_URL") else {
        return;
    };
    let manager = AsyncDieselConnectionManager::<DieselPostgresRawConnection>::new(url);
    let pool = Pool::builder(manager).max_size(2).build().unwrap();

    raw_smoke(pool, "diesel_postgres").await;
}

#[cfg(feature = "diesel-mysql")]
#[tokio::test]
async fn diesel_mysql() {
    use diesel_async::pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool};
    use unidatabase::adapters::diesel::DieselMySqlRawConnection;

    let Some(url) = server_url("DIESEL_MYSQL_URL") else {
        return;
    };
    let manager = AsyncDieselConnectionManager::<DieselMySqlRawConnection>::new(url);
    let pool = Pool::builder(manager).max_size(2).build().unwrap();

    raw_smoke(pool, "diesel_mysql").await;
}
