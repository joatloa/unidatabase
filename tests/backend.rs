//! Backend identity coverage across every bundled SQL adapter.

use unidatabase::backend::{Adapter, Backend, Dialect};

// -------------------- Shared Test Logic --------------------

#[allow(unused)]
fn assert_backend<B: Backend>(adapter: Adapter, dialect: Dialect) {
    assert_eq!(B::ADAPTER, adapter);
    assert_eq!(B::DIALECT, dialect);
}

// -------------------- SQLx --------------------

#[cfg(feature = "sqlx-sqlite")]
#[test]
fn sqlx_sqlite() {
    use unidatabase::adapters::sqlx::SqlxSqlitePool;

    assert_backend::<SqlxSqlitePool>(Adapter::Sqlx, Dialect::Sqlite);
}

#[cfg(feature = "sqlx-postgres")]
#[test]
fn sqlx_postgres() {
    use unidatabase::adapters::sqlx::SqlxPostgresPool;

    assert_backend::<SqlxPostgresPool>(Adapter::Sqlx, Dialect::Postgres);
}

#[cfg(feature = "sqlx-mysql")]
#[test]
fn sqlx_mysql() {
    use unidatabase::adapters::sqlx::SqlxMySqlPool;

    assert_backend::<SqlxMySqlPool>(Adapter::Sqlx, Dialect::MySql);
}

// -------------------- Diesel Async --------------------

#[cfg(feature = "diesel-sqlite")]
#[test]
fn diesel_sqlite() {
    use unidatabase::adapters::diesel::DieselSqlitePool;

    assert_backend::<DieselSqlitePool>(Adapter::Diesel, Dialect::Sqlite);
}

#[cfg(feature = "diesel-postgres")]
#[test]
fn diesel_postgres() {
    use unidatabase::adapters::diesel::DieselPostgresPool;

    assert_backend::<DieselPostgresPool>(Adapter::Diesel, Dialect::Postgres);
}

#[cfg(feature = "diesel-mysql")]
#[test]
fn diesel_mysql() {
    use unidatabase::adapters::diesel::DieselMySqlPool;

    assert_backend::<DieselMySqlPool>(Adapter::Diesel, Dialect::MySql);
}
