//! Transactions, shared pools and migration histories, on every adapter.
#![allow(dead_code, unused_imports)]

#[path = "common/env.rs"]
mod env;

use std::{fmt::Debug, pin::pin, time::Duration};

use futures_util::TryStreamExt;
use unidatabase::*;

// -------------------- Bounds --------------------

/// What the tests need from a pool. It is only ever used by reference.
trait Database:
    Poolable<
        Target: SqlTarget,
        Error: Debug + Send,
        Connection: Driver + Transactionable<Transaction: Driver>,
    > + ExecuteMigration
    + Clone
{
}

impl<P> Database for P where
    P: Poolable<
            Target: SqlTarget,
            Error: Debug + Send,
            Connection: Driver + Transactionable<Transaction: Driver>,
        > + ExecuteMigration
        + Clone
{
}

async fn labels<P: Database>(pool: &P, table: &str) -> Vec<String> {
    let rows: Vec<(String,)> = (&*pool)
        .execute_search(format!("SELECT label FROM {table} ORDER BY label"))
        .await
        .unwrap();
    rows.into_iter().map(|(label,)| label).collect()
}

async fn run<P: Database>(pool: &P, sql: impl Into<String>) {
    let sql = sql.into();
    (&*pool)
        .execute_sql(sql.as_str())
        .await
        .unwrap_or_else(|error| panic!("{sql}: {error}"));
}

// -------------------- Transactions --------------------

#[derive(Debug)]
enum AppError<E> {
    Refused,
    Database(E),
}

impl<E> From<E> for AppError<E> {
    fn from(error: E) -> Self {
        Self::Database(error)
    }
}

async fn transactions<P: Database>(pool: &P, name: &str) {
    let table = format!("{name}_errors");
    run(pool, format!("DROP TABLE IF EXISTS {table}")).await;
    run(pool, format!("CREATE TABLE {table} (label VARCHAR(32))")).await;
    let insert = |label: &str| format!("INSERT INTO {table} (label) VALUES ('{label}')");

    // ----- An application error after a write rolls back
    let sql = insert("refused");
    let outcome: Result<(), AppError<P::Error>> = (&*pool)
        .transaction(async move |tx| {
            tx.execute_sql(sql).await?;
            Err(AppError::Refused)
        })
        .await;
    assert!(matches!(outcome, Err(AppError::Refused)), "{outcome:?}");
    assert!(labels(pool, &table).await.is_empty());

    // ----- A database error converts, and rolls back too
    let sql = insert("failed");
    let outcome: Result<(), AppError<P::Error>> = (&*pool)
        .transaction(async move |tx| {
            tx.execute_sql(sql).await?;
            tx.execute_sql("NOT VALID SQL").await?;
            Ok(())
        })
        .await;
    assert!(matches!(outcome, Err(AppError::Database(_))), "{outcome:?}");
    assert!(labels(pool, &table).await.is_empty());

    // ----- Success commits and returns a value
    let sql = insert("kept");
    let outcome: Result<u8, P::Error> = (&*pool)
        .transaction(async |tx| {
            tx.execute_sql(sql.as_str()).await?;
            Ok(7)
        })
        .await;
    assert_eq!(outcome.unwrap(), 7);
    assert_eq!(labels(pool, &table).await, ["kept"]);

    // ----- Read-only transactions read, and servers refuse their writes
    let query = format!("SELECT label FROM {table}");
    let read_only = TransactionOptions::new().read_only();
    let read: Result<(String,), P::Error> = (&*pool)
        .transaction_with(read_only, async |tx| {
            tx.execute_search_one(query.as_str()).await
        })
        .await;
    assert_eq!(read.unwrap().0, "kept");
    if <P as Backend>::DIALECT != Dialect::Sqlite {
        let sql = insert("read only");
        let written: Result<u64, P::Error> = (&*pool)
            .transaction_with(read_only, async |tx| tx.execute_sql(sql.as_str()).await)
            .await;
        assert!(written.is_err());
    }
    // The option does not outlive its transaction.
    run(pool, insert("later")).await;
    assert_eq!(labels(pool, &table).await, ["kept", "later"]);

    // ----- One row or none
    let none: Option<(String,)> = (&*pool)
        .execute_search_optional(format!("SELECT label FROM {table} WHERE label = 'x'"))
        .await
        .unwrap();
    assert_eq!(none, None);
    let many: Result<(String,), _> = (&*pool).execute_search_one(query.as_str()).await;
    assert_eq!(many.unwrap_err().kind(), ErrorKind::Decode);

    run(pool, format!("DROP TABLE {table}")).await;
}

// -------------------- Streams --------------------

async fn streams<P: Database>(pool: &P, name: &str) {
    // ----- Setup
    let table = format!("{name}_streams");
    run(pool, format!("DROP TABLE IF EXISTS {table}")).await;
    run(pool, format!("CREATE TABLE {table} (label VARCHAR(32))")).await;
    let all: Vec<_> = (0..500).map(|index| format!("row {index:03}")).collect();
    for part in all.chunks(100) {
        let values = part.iter().map(|label| format!("('{label}')"));
        let values = values.collect::<Vec<_>>().join(", ");
        run(pool, format!("INSERT INTO {table} VALUES {values}")).await;
    }
    let query = format!("SELECT label FROM {table} ORDER BY label");

    // ----- Every Row in Order
    let rows: Vec<(String,)> = (&*pool)
        .execute_search_stream(query.as_str())
        .try_collect()
        .await
        .unwrap();
    assert!(rows.iter().map(|(label,)| label).eq(&all));

    // ----- Inside a Transaction
    let sql = query.as_str();
    let first: Result<Option<(String,)>, P::Error> = (&*pool)
        .transaction(async |tx| {
            let mut rows = pin!(tx.execute_search_stream::<(String,)>(sql));
            rows.try_next().await
        })
        .await;
    assert_eq!(first.unwrap().unwrap().0, "row 000");

    // ----- Dropped Early
    // The connection works again afterwards, and the pool gets it back.
    for _ in 0..12 {
        let mut db = pool;
        let mut rows = pin!(db.execute_search_stream::<(String,)>(sql));
        assert_eq!(rows.try_next().await.unwrap().unwrap().0, "row 000");
    }
    assert_eq!(labels(pool, &table).await.len(), 500);

    // ----- Errors End the Stream
    for invalid in ["SELECT nothing FROM nowhere", "SELECT NULL"] {
        let mut db = pool;
        let mut rows = pin!(db.execute_search_stream::<(String,)>(invalid));
        assert!(rows.try_next().await.is_err(), "{invalid}");
        assert!(matches!(rows.try_next().await, Ok(None)), "{invalid}");
    }

    run(pool, format!("DROP TABLE {table}")).await;
}

// -------------------- Migrations --------------------

async fn histories<P: Database>(pool: &P, name: &str) {
    let mut db = pool;
    let table = format!("{name}_histories");
    let history = MigrationHistory::new(format!("{name}_library")).unwrap();
    let default = MigrationHistory::default();
    run(pool, format!("DROP TABLE IF EXISTS {table}")).await;
    run(pool, format!("DROP TABLE IF EXISTS {}", history.table())).await;

    // ----- The table of an older version has no checksums
    run(
        pool,
        format!(
            "CREATE TABLE {} (id VARCHAR(255) PRIMARY KEY)",
            history.table()
        ),
    )
    .await;
    run(
        pool,
        format!("INSERT INTO {} (id) VALUES ('0_old')", history.table()),
    )
    .await;

    let old = Migration::new("0_old", "this ran long ago");
    let create = Migration::new(
        "1_create",
        format!("CREATE TABLE {table} (label VARCHAR(32));\nINSERT INTO {table} VALUES ('a')"),
    )
    .with_down(format!("DROP TABLE {table}"));
    let migrator = |migrations: Vec<Migration>| {
        Migrator::new(migrations)
            .unwrap()
            .with_history(history.clone())
    };

    let first = migrator(vec![old.clone(), create.clone()]);
    assert_eq!(first.pending(&mut db).await.unwrap(), [&create]);
    first.run(&mut db).await.unwrap();
    first.run(&mut db).await.unwrap();
    assert_eq!(labels(pool, &table).await, ["a"]);

    // ----- Histories are separate
    let shared = db.applied_migrations(&default).await.unwrap();
    assert!(!shared.contains(&create.id));

    // ----- Only the content of an applied script matters
    let mut converted = create.clone();
    converted.up = converted.up.replace('\n', "\r\n");
    migrator(vec![old.clone(), converted])
        .run(&mut db)
        .await
        .unwrap();

    let mut changed = create.clone();
    changed.up.push_str("; SELECT 1");
    let new = Migration::new("0_new", format!("INSERT INTO {table} VALUES ('new')"));
    let error = migrator(vec![new, changed]).run(&mut db).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Migration, "{error}");
    assert!(error.to_string().contains("1_create"), "{error}");
    // Nothing was applied, not even the migration before it.
    assert_eq!(labels(pool, &table).await, ["a"]);

    // ----- Applying and rolling back twice does nothing the second time
    db.apply_migration(&history, &create).await.unwrap();
    db.rollback_migration(&history, &create).await.unwrap();
    db.rollback_migration(&history, &create).await.unwrap();
    assert_eq!(
        db.applied_migrations(&history).await.unwrap(),
        ["0_old".to_owned()]
    );

    run(pool, format!("DROP TABLE {}", history.table())).await;
}

/// Callers that apply and roll back one migration directly, all at once.
async fn direct_calls_are_locked<P>(pools: Vec<P>, name: &str)
where
    P: Database + Send + 'static,
{
    let history = MigrationHistory::new(format!("{name}_direct")).unwrap();
    let table = format!("{name}_direct_probe");
    run(&pools[0], format!("DROP TABLE IF EXISTS {table}")).await;
    run(
        &pools[0],
        format!("DROP TABLE IF EXISTS {}", history.table()),
    )
    .await;

    // Both scripts fail if they run twice.
    let migration = Migration::new("1", format!("CREATE TABLE {table} (n INTEGER)"))
        .with_down(format!("DROP TABLE {table}"));

    let mut pools = pools;
    for up in [true, false] {
        let calls: Vec<_> = pools
            .into_iter()
            .map(|pool| {
                let (history, migration) = (history.clone(), migration.clone());
                tokio::spawn(async move {
                    let mut db = &pool;
                    if up {
                        db.apply_migration(&history, &migration).await.unwrap();
                    } else {
                        db.rollback_migration(&history, &migration).await.unwrap();
                    }
                    pool
                })
            })
            .collect();
        pools = Vec::new();
        for call in calls {
            pools.push(call.await.unwrap());
        }
        let applied = (&pools[0]).applied_migrations(&history).await.unwrap();
        assert_eq!(applied.len(), usize::from(up));
    }

    run(&pools[0], format!("DROP TABLE {}", history.table())).await;
}

/// A cancelled migration must not leave its lock on a pooled connection.
async fn cancellation<P: Database>(pool: &P, other: &P, name: &str) {
    let mut db = pool;
    let history = MigrationHistory::new(format!("{name}_cancelled")).unwrap();
    run(pool, format!("DROP TABLE IF EXISTS {}", history.table())).await;

    let slow = Migration::new("slow", "DO SLEEP(2);");
    let call = db.apply_migration(&history, &slow);
    assert!(
        tokio::time::timeout(Duration::from_millis(700), call)
            .await
            .is_err()
    );

    // Far less than the 60 seconds that the lock is waited for.
    let applied = tokio::time::timeout(Duration::from_secs(20), async {
        let mut db = other;
        db.applied_migrations(&history).await
    });
    assert!(applied.await.expect("the lock is free").unwrap().is_empty());

    // The pool still works, with a new connection.
    run(pool, format!("DROP TABLE {}", history.table())).await;
}

// -------------------- Adapters --------------------

macro_rules! tests {
    ($name:ident, $feature:literal, $connect:expr $(, $cancellation:ident)?) => {
        #[cfg(feature = $feature)]
        mod $name {
            use super::*;

            #[tokio::test]
            async fn transactions() {
                let Some(pool) = $connect(concat!(stringify!($name), "_tx")).await else { return };
                super::transactions(&pool, stringify!($name)).await;
            }

            #[tokio::test]
            async fn streams() {
                let Some(pool) = $connect(concat!(stringify!($name), "_streams")).await else { return };
                super::streams(&pool, stringify!($name)).await;
            }

            #[tokio::test]
            async fn histories() {
                let Some(pool) = $connect(concat!(stringify!($name), "_hist")).await else { return };
                super::histories(&pool, stringify!($name)).await;
            }

            #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
            async fn direct_calls_are_locked() {
                let file = concat!(stringify!($name), "_direct");
                let Some(first) = $connect(file).await else { return };
                let mut pools = vec![first];
                for _ in 0..5 {
                    // SQLite: the same file, without deleting it.
                    pools.push($connect(concat!("+", stringify!($name), "_direct")).await.unwrap());
                }
                super::direct_calls_are_locked(pools, stringify!($name)).await;
            }

            $(
                #[tokio::test]
                async fn $cancellation() {
                    let Some(pool) = $connect("").await else { return };
                    let other = $connect("").await.unwrap();
                    super::cancellation(&pool, &other, stringify!($name)).await;
                }
            )?
        }
    };
}

/// A new file, or the existing one if the name starts with `+`.
fn file(name: &str) -> String {
    match name.strip_prefix('+') {
        Some(name) => format!("{}/{name}.db", env!("CARGO_TARGET_TMPDIR")),
        None => env::sqlite_file(name),
    }
}

#[cfg(feature = "sqlx-sqlite")]
async fn sqlx_sqlite(name: &str) -> Option<::sqlx::SqlitePool> {
    let options = ::sqlx::sqlite::SqliteConnectOptions::new()
        .filename(file(name))
        .create_if_missing(true);
    Some(::sqlx::SqlitePool::connect_with(options).await.unwrap())
}

macro_rules! diesel_pool {
    ($database:ident, $pool:ident, $url:expr) => {{
        use diesel_async::pooled_connection::AsyncDieselConnectionManager;
        use unidatabase::adapter::diesel::$database::$pool;
        $pool::builder(AsyncDieselConnectionManager::new($url))
            .max_size(1)
            .build()
            .unwrap()
    }};
}

#[cfg(feature = "diesel-sqlite")]
async fn diesel_sqlite(name: &str) -> Option<unidatabase::adapter::diesel::sqlite::SqlitePool> {
    Some(diesel_pool!(sqlite, SqlitePool, file(name)))
}

#[cfg(feature = "sqlx-postgres")]
async fn sqlx_postgres(_: &str) -> Option<::sqlx::PgPool> {
    let url = env::server_url("SQLX_POSTGRES_URL")?;
    Some(::sqlx::PgPool::connect(&url).await.unwrap())
}

#[cfg(feature = "sqlx-mysql")]
async fn sqlx_mysql(_: &str) -> Option<::sqlx::MySqlPool> {
    let url = env::server_url("SQLX_MYSQL_URL")?;
    Some(::sqlx::MySqlPool::connect(&url).await.unwrap())
}

#[cfg(feature = "diesel-postgres")]
async fn diesel_postgres(_: &str) -> Option<unidatabase::adapter::diesel::postgres::PgPool> {
    let url = env::server_url("DIESEL_POSTGRES_URL")?;
    Some(diesel_pool!(postgres, PgPool, url))
}

#[cfg(feature = "diesel-mysql")]
async fn diesel_mysql(_: &str) -> Option<unidatabase::adapter::diesel::mysql::MySqlPool> {
    let url = env::server_url("DIESEL_MYSQL_URL")?;
    Some(diesel_pool!(mysql, MySqlPool, url))
}

tests!(sqlx_sqlite, "sqlx-sqlite", crate::sqlx_sqlite);
tests!(diesel_sqlite, "diesel-sqlite", crate::diesel_sqlite);
tests!(sqlx_postgres, "sqlx-postgres", crate::sqlx_postgres);
tests!(diesel_postgres, "diesel-postgres", crate::diesel_postgres);
tests!(sqlx_mysql, "sqlx-mysql", crate::sqlx_mysql, cancellation);
tests!(
    diesel_mysql,
    "diesel-mysql",
    crate::diesel_mysql,
    cancellation
);

#[test]
fn invalid_migrations_are_typed_errors() {
    let named = |id: &str| Migration::new(id, "SELECT 1");
    assert_eq!(
        Migrator::new(vec![named(" ")]).unwrap_err(),
        MigrationError::EmptyId
    );
    assert_eq!(
        Migrator::new(vec![named("a"), named("a")]).unwrap_err(),
        MigrationError::DuplicateId("a".into())
    );
    for name in ["", "1a", "a-b", "a b", &"a".repeat(64)] {
        assert!(MigrationHistory::new(name).is_err(), "{name}");
    }
    // The published test vector of 128-bit FNV-1a.
    assert_eq!(
        Migration::new("x", "a").checksum().as_deref(),
        Some("d228cb696f1a8caf78912b704e4a8964")
    );
    assert_eq!(Migration::new("x", " \n").checksum(), None);
}
