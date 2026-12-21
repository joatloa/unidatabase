//! Migration capability coverage across every bundled SQL adapter.

use std::fmt::Debug;

use unidatabase::capabilities::{Migration, Migrationable, Migrator};

async fn migration_lifecycle<D>(mut db: D, id: &'static str, table: &'static str)
where
    D: Migrationable,
    D::Error: Debug,
{
    let up = format!("CREATE TABLE {table} (label TEXT NOT NULL)");
    let down = format!("DROP TABLE {table}");
    let migrator = Migrator::new(vec![Migration::new(id, up, Some(down))]).unwrap();

    // Clear this test's prior state so it can be rerun against a shared DB.
    migrator.rollback(&mut db).await.unwrap();
    assert_eq!(migrator.pending(&mut db).await.unwrap().len(), 1);
    migrator.run(&mut db).await.unwrap();
    assert!(
        db.applied_migrations()
            .await
            .unwrap()
            .contains(&id.to_owned())
    );
    assert!(migrator.pending(&mut db).await.unwrap().is_empty());

    assert_eq!(
        migrator.rollback(&mut db).await.unwrap(),
        Some(id.to_owned())
    );
    assert!(
        !db.applied_migrations()
            .await
            .unwrap()
            .contains(&id.to_owned())
    );
    assert_eq!(migrator.pending(&mut db).await.unwrap().len(), 1);

    // Applying after rollback proves the down SQL removed the created table.
    migrator.run(&mut db).await.unwrap();
    assert!(
        db.applied_migrations()
            .await
            .unwrap()
            .contains(&id.to_owned())
    );
    assert_eq!(
        migrator.rollback(&mut db).await.unwrap(),
        Some(id.to_owned())
    );
    assert!(
        !db.applied_migrations()
            .await
            .unwrap()
            .contains(&id.to_owned())
    );
}

#[cfg(feature = "sqlx-sqlite")]
mod sqlx_sqlite {
    use super::migration_lifecycle;

    async fn pool() -> unidatabase::adapters::sqlx::SqlxSqlitePool {
        sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .min_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect("sqlite::memory:")
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn migrations_apply_rollback_and_apply_again() {
        migration_lifecycle(
            pool().await,
            "test_sqlx_sqlite_migrations",
            "unidatabase_sqlx_sqlite_migration_probe",
        )
        .await;
    }
}

#[cfg(feature = "diesel-sqlite")]
mod diesel_sqlite {
    use super::migration_lifecycle;
    use diesel_async::pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool};
    use unidatabase::adapters::diesel::DieselSqliteRawConnection;

    async fn pool() -> unidatabase::adapters::diesel::DieselSqlitePool {
        let manager = AsyncDieselConnectionManager::<DieselSqliteRawConnection>::new(":memory:");
        Pool::builder(manager).max_size(1).build().unwrap()
    }

    #[tokio::test]
    async fn migrations_apply_rollback_and_apply_again() {
        migration_lifecycle(
            pool().await,
            "test_diesel_sqlite_migrations",
            "unidatabase_diesel_sqlite_migration_probe",
        )
        .await;
    }
}

#[cfg(feature = "sqlx-postgres")]
mod sqlx_postgres {
    use super::migration_lifecycle;

    async fn pool(url: &str) -> unidatabase::adapters::sqlx::SqlxPostgresPool {
        sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(url)
            .await
            .expect("connect to PostgreSQL test database")
    }

    #[tokio::test]
    async fn migrations_apply_rollback_and_apply_again() {
        let Ok(url) = std::env::var("SQLX_POSTGRES_URL") else {
            if std::env::var_os("CI").is_some() {
                panic!("SQLX_POSTGRES_URL must be set in CI");
            }
            eprintln!("skipping SQLx PostgreSQL migration test: SQLX_POSTGRES_URL is not set");
            return;
        };
        migration_lifecycle(
            pool(&url).await,
            "test_sqlx_postgres_migrations",
            "unidatabase_sqlx_postgres_migration_probe",
        )
        .await;
    }
}

#[cfg(feature = "sqlx-mysql")]
mod sqlx_mysql {
    use super::migration_lifecycle;

    async fn pool(url: &str) -> unidatabase::adapters::sqlx::SqlxMySqlPool {
        sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(1)
            .connect(url)
            .await
            .expect("connect to MySQL test database")
    }

    #[tokio::test]
    async fn migrations_apply_rollback_and_apply_again() {
        let Ok(url) = std::env::var("SQLX_MYSQL_URL") else {
            if std::env::var_os("CI").is_some() {
                panic!("SQLX_MYSQL_URL must be set in CI");
            }
            eprintln!("skipping SQLx MySQL migration test: SQLX_MYSQL_URL is not set");
            return;
        };
        migration_lifecycle(
            pool(&url).await,
            "test_sqlx_mysql_migrations",
            "unidatabase_sqlx_mysql_migration_probe",
        )
        .await;
    }
}

#[cfg(feature = "diesel-postgres")]
mod diesel_postgres {
    use super::migration_lifecycle;
    use diesel_async::pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool};
    use unidatabase::adapters::diesel::DieselPostgresRawConnection;

    async fn pool(url: &str) -> unidatabase::adapters::diesel::DieselPostgresPool {
        let manager = AsyncDieselConnectionManager::<DieselPostgresRawConnection>::new(url);
        Pool::builder(manager).max_size(1).build().unwrap()
    }

    #[tokio::test]
    async fn migrations_apply_rollback_and_apply_again() {
        let Ok(url) = std::env::var("DIESEL_POSTGRES_URL") else {
            if std::env::var_os("CI").is_some() {
                panic!("DIESEL_POSTGRES_URL must be set in CI");
            }
            eprintln!("skipping Diesel PostgreSQL migration test: DIESEL_POSTGRES_URL is not set");
            return;
        };
        migration_lifecycle(
            pool(&url).await,
            "test_diesel_postgres_migrations",
            "unidatabase_diesel_postgres_migration_probe",
        )
        .await;
    }
}

#[cfg(feature = "diesel-mysql")]
mod diesel_mysql {
    use super::migration_lifecycle;
    use diesel_async::pooled_connection::{AsyncDieselConnectionManager, deadpool::Pool};
    use unidatabase::adapters::diesel::DieselMySqlRawConnection;

    async fn pool(url: &str) -> unidatabase::adapters::diesel::DieselMySqlPool {
        let manager = AsyncDieselConnectionManager::<DieselMySqlRawConnection>::new(url);
        Pool::builder(manager).max_size(1).build().unwrap()
    }

    #[tokio::test]
    async fn migrations_apply_rollback_and_apply_again() {
        let Ok(url) = std::env::var("DIESEL_MYSQL_URL") else {
            if std::env::var_os("CI").is_some() {
                panic!("DIESEL_MYSQL_URL must be set in CI");
            }
            eprintln!("skipping Diesel MySQL migration test: DIESEL_MYSQL_URL is not set");
            return;
        };
        migration_lifecycle(
            pool(&url).await,
            "test_diesel_mysql_migrations",
            "unidatabase_diesel_mysql_migration_probe",
        )
        .await;
    }
}
