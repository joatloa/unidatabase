//! Behaviour every SQL adapter must share, written once per database.
//!
//! Each adapter's test files list the tests and build the executors; the
//! bodies live here, so SQLx and Diesel are held to the same expectations.

// A test target only uses the parts its enabled features need.
#![allow(dead_code)]

use unidatabase::*;

// Shared with the builder tests.
#[path = "../../common/env.rs"]
mod env;
// A single backend does not use both.
#[allow(unused_imports)]
pub use env::{server_url, sqlite_file};

#[cfg(any(feature = "sqlx-mysql", feature = "diesel-mysql"))]
pub mod mysql;
#[cfg(any(feature = "sqlx-postgres", feature = "diesel-postgres"))]
pub mod postgres;
#[cfg(any(feature = "sqlx-sqlite", feature = "diesel-sqlite"))]
pub mod sqlite;

// -------------------- Bounds --------------------

/// What every SQL executor can do with rows.
pub trait Queries:
    ExecuteSql + ExecuteSearch + ExecuteInsert + ExecuteUpdate + ExecuteDelete
where
    Self::Target: SqlTarget,
{
}

impl<D> Queries for D
where
    D: ExecuteSql + ExecuteSearch + ExecuteInsert + ExecuteUpdate + ExecuteDelete,
    D::Target: SqlTarget,
{
}

// -------------------- Helpers --------------------

/// Fails to compile if a future cannot move between threads.
pub fn send<F: Future + Send>(future: F) -> F {
    future
}

/// Runs setup statements in order.
pub async fn setup<D>(db: &mut D, statements: &[String])
where
    D: ExecuteSql,
    D::Target: SqlTarget,
{
    for sql in statements {
        db.execute_sql(sql.as_str())
            .await
            .unwrap_or_else(|error| panic!("{sql}: {error}"));
    }
}

/// The number of rows in a table or view.
pub async fn count<D>(db: &mut D, table: &str) -> i64
where
    D: ExecuteSearch,
    D::Target: SqlTarget,
{
    let rows: Vec<(i64,)> = db
        .execute_search(format!("SELECT COUNT(*) FROM {table}"))
        .await
        .unwrap();

    rows[0].0
}

/// Checks what an executor says about itself.
pub fn assert_identity<C: Context>(adapter: Adapter, dialect: Dialect) {
    assert_eq!(<C as Backend>::ADAPTER, adapter);
    assert_eq!(<C as Backend>::DIALECT, dialect);
}

/// Checks that a failed statement is classified as the violation it is.
pub fn assert_violation<T: std::fmt::Debug, E: DatabaseError>(
    result: Result<T, E>,
    constraint: ConstraintKind,
) {
    let error = result.expect_err("the constraint must be violated");

    assert_eq!(error.kind(), ErrorKind::Execute, "{error}");
    assert_eq!(error.constraint(), Some(constraint), "{error}");
}

// -------------------- Pooling --------------------

/// Takes the only connection of a pool, gives it back and takes it again.
///
/// The pool must hold one connection and give up waiting quickly.
pub async fn pooling<P>(pool: &P)
where
    P: Poolable,
    P::Target: SqlTarget,
    P::Connection: ExecuteSearch,
{
    let mut connection = send(pool.acquire()).await.unwrap();
    let rows: Vec<(i64,)> = connection.execute_search("SELECT 1").await.unwrap();
    assert_eq!(rows, [(1,)]);

    let exhausted = pool.acquire().await;
    let error = exhausted.err().expect("the pool has no second connection");
    assert_eq!(error.kind(), ErrorKind::Connection, "{error}");

    drop(connection);

    let mut again = pool.acquire().await.unwrap();
    let rows: Vec<(i64,)> = again.execute_search("SELECT 2").await.unwrap();
    assert_eq!(rows, [(2,)]);
}

// -------------------- Migrations --------------------

/// Applies, rolls back and reapplies one migration.
///
/// Twice: the second apply fails if the rollback left the table behind.
pub async fn migration_lifecycle<D: ExecuteMigration>(db: &mut D, name: &str) {
    let table = format!("{name}_probe");
    let migration = Migration::new(
        name.to_owned(),
        format!("CREATE TABLE {table} (label TEXT NOT NULL)"),
    )
    .with_down(format!("DROP TABLE IF EXISTS {table}"));

    // Clear anything left over from an earlier run.
    db.rollback_migration(&MigrationHistory::default(), &migration)
        .await
        .unwrap();

    for _ in 0..2 {
        send(db.apply_migration(&MigrationHistory::default(), &migration))
            .await
            .unwrap();
        assert!(
            db.applied_migrations(&MigrationHistory::default())
                .await
                .unwrap()
                .contains(&migration.id)
        );

        send(db.rollback_migration(&MigrationHistory::default(), &migration))
            .await
            .unwrap();
        assert!(
            !db.applied_migrations(&MigrationHistory::default())
                .await
                .unwrap()
                .contains(&migration.id)
        );
    }
}
