//! Migration capability coverage across every bundled SQL adapter.

use std::fmt::Debug;

use unidatabase::capabilities::{Migration, Migrationable};

// -------------------- Shared Test Logic --------------------

/// Applies, rolls back and reapplies one migration, then cleans up.
/// `name` keeps each backend's id and table separate on a shared server.
#[allow(unused)]
async fn migration_lifecycle<D>(mut db: D, name: &str)
where
    D: Migrationable,
    D::Error: Debug,
{
    let table = format!("unidatabase_{name}_migration_probe");
    let migration = Migration {
        id: format!("test_{name}_migrations"),
        up: format!("CREATE TABLE {table} (label TEXT NOT NULL)"),
        down: Some(format!("DROP TABLE IF EXISTS {table}")),
    };

    // Clear anything left over from an earlier run.
    db.rollback_migration(&migration).await.unwrap();
    assert!(!is_applied(&mut db, &migration).await);

    // Twice: the second apply fails if rollback left the table behind.
    for _ in 0..2 {
        db.apply_migration(&migration).await.unwrap();
        assert!(is_applied(&mut db, &migration).await);

        db.rollback_migration(&migration).await.unwrap();
        assert!(!is_applied(&mut db, &migration).await);
    }
}

async fn is_applied<D>(db: &mut D, migration: &Migration) -> bool
where
    D: Migrationable,
    D::Error: Debug,
{
    db.applied_migrations()
        .await
        .unwrap()
        .contains(&migration.id)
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

    migration_lifecycle(pool, "sqlx_sqlite").await;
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

    migration_lifecycle(pool, "sqlx_postgres").await;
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

    migration_lifecycle(pool, "sqlx_mysql").await;
}

// -------------------- Diesel Async --------------------

#[cfg(feature = "diesel-sqlite")]
#[tokio::test]
async fn diesel_sqlite() {
    use diesel_async::pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool};
    use unidatabase::adapters::diesel::DieselSqliteRawConnection;

    let manager = AsyncDieselConnectionManager::<DieselSqliteRawConnection>::new(":memory:");
    let pool = Pool::builder(manager).max_size(1).build().unwrap();

    migration_lifecycle(pool, "diesel_sqlite").await;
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
    let pool = Pool::builder(manager).max_size(1).build().unwrap();

    migration_lifecycle(pool, "diesel_postgres").await;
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
    let pool = Pool::builder(manager).max_size(1).build().unwrap();

    migration_lifecycle(pool, "diesel_mysql").await;
}
