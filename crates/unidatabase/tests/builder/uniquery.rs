//! Uniquery's builders against real databases.
//!
//! Each input trait has one test body. A builder compiles itself for whichever
//! database runs it, so the same body serves SQLite, PostgreSQL and MySQL; the
//! modules at the bottom connect and pick the bodies each database supports.
//!
//! Setup and checks use raw SQL, so that a test exercises only its own builder.

// Without a database feature there is nothing to run.
#![cfg(all(
    feature = "uniquery",
    any(
        feature = "sqlx-sqlite",
        feature = "sqlx-postgres",
        feature = "sqlx-mysql"
    )
))]
// A single database does not use every body.
#![allow(dead_code)]

#[path = "../common/env.rs"]
mod env;

use unidatabase::*;
use uniquery::{
    AlterTable, Column, CreateIndex, CreateTable, CreateView, Delete, DropIndex, DropTable,
    DropView, Insert, Select, Update, col,
    node::{ColumnDataType, RawNode},
    sql, val,
};
#[cfg(feature = "sqlx-postgres")]
use uniquery::{AlterType, CreateType, DropType, Merge, RefreshMaterializedView};
#[cfg(any(feature = "sqlx-postgres", feature = "sqlx-mysql"))]
use uniquery::{CreateSchema, DropSchema};

// -------------------- Helpers --------------------

/// Runs setup statements in order.
async fn setup<D>(db: &mut D, statements: &[String])
where
    D: ExecuteSql,
    D::Target: SqlTarget,
{
    for statement in statements {
        db.execute_sql(statement.as_str())
            .await
            .unwrap_or_else(|error| panic!("{statement}: {error}"));
    }
}

/// Creates a table of `id` and `score` holding (1, 10), (2, 20) and (3, 30).
async fn scores<D>(db: &mut D, table: &str)
where
    D: ExecuteSql,
    D::Target: SqlTarget,
{
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INTEGER PRIMARY KEY, score INTEGER NOT NULL)"),
            format!("INSERT INTO {table} (id, score) VALUES (1, 10), (2, 20), (3, 30)"),
        ],
    )
    .await;
}

/// Every `(id, score)` of a table, ordered by id.
async fn rows<D>(db: &mut D, table: &str) -> Vec<(i64, i64)>
where
    D: ExecuteSearch,
    D::Target: SqlTarget,
{
    db.execute_search(format!("SELECT id, score FROM {table} ORDER BY id"))
        .await
        .unwrap()
}

/// Whether a statement runs, for checking that something exists.
async fn runs<D>(db: &mut D, statement: String) -> bool
where
    D: ExecuteSql,
    D::Target: SqlTarget,
{
    db.execute_sql(statement).await.is_ok()
}

// -------------------- Searchable --------------------

async fn search<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteSearch,
    D::Target: SqlTarget,
{
    scores(db, table).await;

    let query = || {
        Select::from(table)
            .select(("id", "score"))
            .where_(col("score").gt(val(10)))
            .order_by(col("id").desc())
    };

    let found: Vec<(i64, i64)> = query().execute(db).await.unwrap();
    assert_eq!(found, [(3, 30), (2, 20)]);

    // The operation node is an input too.
    let found: Vec<(i64, i64)> = query().build().execute(db).await.unwrap();
    assert_eq!(found, [(3, 30), (2, 20)]);
}

// -------------------- Insertable --------------------

async fn insert<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteSearch + ExecuteInsert,
    D::Target: SqlTarget,
{
    scores(db, table).await;

    let result = Insert::into(table)
        .columns(("id", "score"))
        .values((4, 40))
        .values((5, 50))
        .execute(db)
        .await
        .unwrap();
    assert_eq!(result.rows_affected, 2);

    let result = Insert::into(table)
        .columns(("id", "score"))
        .values((6, 60))
        .build()
        .execute(db)
        .await
        .unwrap();
    assert_eq!(result.rows_affected, 1);

    assert_eq!(rows(db, table).await[3..], [(4, 40), (5, 50), (6, 60)]);
}

/// Not for MySQL, which has no `RETURNING`.
async fn insert_returning<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteSearch + ExecuteInsert,
    D::Target: SqlTarget + SupportsReturning,
{
    scores(db, table).await;

    let returned: Vec<(i64, i64)> = Insert::into(table)
        .columns(("id", "score"))
        .values((4, 40))
        .returning(("id", "score"))
        .execute_returning(db)
        .await
        .unwrap();

    assert_eq!(returned, [(4, 40)]);
    assert_eq!(rows(db, table).await.len(), 4);
}

// -------------------- Updatable --------------------

async fn update<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteSearch + ExecuteUpdate,
    D::Target: SqlTarget,
{
    scores(db, table).await;

    let result = Update::table(table)
        .set("score", 0)
        .where_(col("id").gt(val(1)))
        .execute(db)
        .await
        .unwrap();
    assert_eq!(result.rows_affected, 2);

    let result = Update::table(table)
        .set("score", 5)
        .where_(col("id").eq(val(1)))
        .build()
        .execute(db)
        .await
        .unwrap();
    assert_eq!(result.rows_affected, 1);

    assert_eq!(rows(db, table).await, [(1, 5), (2, 0), (3, 0)]);
}

/// Not for MySQL, which has no `RETURNING`.
async fn update_returning<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteSearch + ExecuteUpdate,
    D::Target: SqlTarget + SupportsReturning,
{
    scores(db, table).await;

    let returned: Vec<(i64, i64)> = Update::table(table)
        .set("score", 99)
        .where_(col("id").eq(val(2)))
        .returning(("id", "score"))
        .execute_returning(db)
        .await
        .unwrap();

    assert_eq!(returned, [(2, 99)]);
}

// -------------------- Deletable --------------------

async fn delete<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteSearch + ExecuteDelete,
    D::Target: SqlTarget,
{
    scores(db, table).await;

    let result = Delete::from(table)
        .where_(col("id").eq(val(1)))
        .execute(db)
        .await
        .unwrap();
    assert_eq!(result.rows_affected, 1);

    let result = Delete::from(table)
        .where_(col("id").eq(val(2)))
        .build()
        .execute(db)
        .await
        .unwrap();
    assert_eq!(result.rows_affected, 1);

    assert_eq!(rows(db, table).await, [(3, 30)]);
}

/// Not for MySQL, which has no `RETURNING`.
async fn delete_returning<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteSearch + ExecuteDelete,
    D::Target: SqlTarget + SupportsReturning,
{
    scores(db, table).await;

    let returned: Vec<(i64, i64)> = Delete::from(table)
        .where_(col("id").eq(val(3)))
        .returning(("id", "score"))
        .execute_returning(db)
        .await
        .unwrap();

    assert_eq!(returned, [(3, 30)]);
    assert_eq!(rows(db, table).await.len(), 2);
}

// -------------------- Sqlable --------------------

async fn raw_sql<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteSearch,
    D::Target: SqlTarget,
{
    scores(db, table).await;

    // A raw expression, with its argument bound.
    let affected = sql(&format!("UPDATE {table} SET score = {{}}"), (7,))
        .execute(db)
        .await
        .unwrap();
    assert_eq!(affected, 3);

    let found: Vec<(i64,)> = sql(&format!("SELECT score FROM {table} WHERE id = {{}}"), (2,))
        .execute_returning(db)
        .await
        .unwrap();
    assert_eq!(found, [(7,)]);

    // A raw node.
    let node = RawNode {
        sql_fragments: vec![format!("DELETE FROM {table}")],
        parameters: Vec::new(),
    };
    assert_eq!(node.execute(db).await.unwrap(), 3);
}

// -------------------- Tables --------------------

fn integer(name: &str) -> Column {
    Column::new(name, ColumnDataType::Integer)
}

async fn create_table<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteSearch + ExecuteCreateTable,
    D::Target: SqlTarget,
{
    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;

    let builder = || {
        CreateTable::new(table)
            .column(integer("id").primary_key())
            .column(integer("score").not_null().default(1))
    };

    builder().execute(db).await.unwrap();

    setup(db, &[format!("INSERT INTO {table} (id) VALUES (1)")]).await;
    assert_eq!(rows(db, table).await, [(1, 1)]);

    // A second time only succeeds when asked to tolerate the table.
    assert!(builder().execute(db).await.is_err());
    builder().if_not_exists().build().execute(db).await.unwrap();
}

async fn drop_table<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteDropTable,
    D::Target: SqlTarget,
{
    scores(db, table).await;

    DropTable::new(table).execute(db).await.unwrap();
    assert!(!runs(db, format!("SELECT * FROM {table}")).await);

    assert!(DropTable::new(table).execute(db).await.is_err());
    DropTable::new(table)
        .if_exists()
        .build()
        .execute(db)
        .await
        .unwrap();
}

async fn alter_table<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteSearch + ExecuteAlterTable,
    D::Target: SqlTarget,
{
    scores(db, table).await;

    AlterTable::new(table)
        .add_column(integer("rank").not_null().default(7))
        .execute(db)
        .await
        .unwrap();
    AlterTable::new(table)
        .rename_column("rank", "position")
        .build()
        .execute(db)
        .await
        .unwrap();

    let found: Vec<(i64,)> = db
        .execute_search(format!("SELECT position FROM {table} WHERE id = 1"))
        .await
        .unwrap();
    assert_eq!(found, [(7,)]);

    AlterTable::new(table)
        .drop_column("position")
        .execute(db)
        .await
        .unwrap();
    assert!(!runs(db, format!("SELECT position FROM {table}")).await);
}

// -------------------- Indexes --------------------

/// A statement that a unique index on `score` rejects.
fn duplicate(table: &str, id: i64) -> String {
    format!("INSERT INTO {table} (id, score) VALUES ({id}, 10)")
}

async fn create_index<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteCreateIndex,
    D::Target: SqlTarget,
{
    scores(db, table).await;

    CreateIndex::new(format!("{table}_score"))
        .on(table)
        .columns("score")
        .unique()
        .execute(db)
        .await
        .unwrap();
    assert!(!runs(db, duplicate(table, 4)).await);

    CreateIndex::new(format!("{table}_both"))
        .on(table)
        .columns(("id", "score"))
        .build()
        .execute(db)
        .await
        .unwrap();
}

/// MySQL names an index's table when dropping it, the others must not.
async fn drop_index<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteDropIndex,
    D::Target: SqlTarget,
{
    scores(db, table).await;

    let index = format!("{table}_score");
    setup(
        db,
        &[format!("CREATE UNIQUE INDEX {index} ON {table} (score)")],
    )
    .await;

    let builder = DropIndex::new(&index);
    let builder = if <D as Backend>::DIALECT == Dialect::MySql {
        builder.on(table)
    } else {
        builder
    };
    builder.execute(db).await.unwrap();

    // Nothing rejects a duplicate any more.
    assert!(runs(db, duplicate(table, 4)).await);
}

// -------------------- Views --------------------

/// The rows with a score above ten.
fn high_scores(table: &str) -> Select {
    Select::from(table)
        .select(("id", "score"))
        .where_(col("score").gt(val(10)))
}

async fn create_view<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteSearch + ExecuteCreateView,
    D::Target: SqlTarget,
{
    let view = format!("{table}_view");
    setup(db, &[format!("DROP VIEW IF EXISTS {view}")]).await;
    scores(db, table).await;

    CreateView::new(&view)
        .as_select(high_scores(table))
        .execute(db)
        .await
        .unwrap();

    assert_eq!(rows(db, &view).await, [(2, 20), (3, 30)]);
}

async fn drop_view<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteDropView,
    D::Target: SqlTarget,
{
    let view = format!("{table}_view");
    setup(db, &[format!("DROP VIEW IF EXISTS {view}")]).await;
    scores(db, table).await;
    setup(
        db,
        &[format!("CREATE VIEW {view} AS SELECT id FROM {table}")],
    )
    .await;

    DropView::new(&view).execute(db).await.unwrap();
    assert!(!runs(db, format!("SELECT * FROM {view}")).await);

    DropView::new(&view)
        .if_exists()
        .build()
        .execute(db)
        .await
        .unwrap();
}

// -------------------- Schemas --------------------

#[cfg(any(feature = "sqlx-postgres", feature = "sqlx-mysql"))]
async fn create_schema<D>(db: &mut D, schema: &str)
where
    D: ExecuteSql + ExecuteCreateSchema,
    D::Target: SqlTarget + SupportsSchemas,
{
    // MySQL has no `CASCADE`, so the contents go first.
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {schema}.probe"),
            format!("DROP SCHEMA IF EXISTS {schema}"),
        ],
    )
    .await;

    CreateSchema::new(schema).execute(db).await.unwrap();
    setup(db, &[format!("CREATE TABLE {schema}.probe (id INTEGER)")]).await;

    CreateSchema::new(schema)
        .if_not_exists()
        .build()
        .execute(db)
        .await
        .unwrap();
}

#[cfg(any(feature = "sqlx-postgres", feature = "sqlx-mysql"))]
async fn drop_schema<D>(db: &mut D, schema: &str)
where
    D: ExecuteSql + ExecuteDropSchema,
    D::Target: SqlTarget + SupportsSchemas,
{
    setup(
        db,
        &[
            format!("DROP SCHEMA IF EXISTS {schema}"),
            format!("CREATE SCHEMA {schema}"),
        ],
    )
    .await;

    DropSchema::new(schema).execute(db).await.unwrap();
    assert!(!runs(db, format!("CREATE TABLE {schema}.probe (id INTEGER)")).await);

    DropSchema::new(schema)
        .if_exists()
        .build()
        .execute(db)
        .await
        .unwrap();
}

// -------------------- Mergeable (PostgreSQL) --------------------

/// Updates ids found in `table` from `source`, inserts the others.
#[cfg(feature = "sqlx-postgres")]
fn upsert(table: &str, source: &str) -> Merge {
    Merge::into(table)
        .using(
            source,
            col(format!("{table}.id")).eq(col(format!("{source}.id"))),
        )
        .when_matched()
        .then_update(|update| update.set("score", col(format!("{source}.score"))))
        .when_not_matched()
        .then_insert(
            ("id", "score"),
            (col(format!("{source}.id")), col(format!("{source}.score"))),
        )
}

#[cfg(feature = "sqlx-postgres")]
async fn merge<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteSearch + ExecuteMerge,
    D::Target: SqlTarget + SupportsReturning + SupportsMerge,
{
    let source = format!("{table}_source");
    scores(db, table).await;
    scores(db, &source).await;
    // The source holds (2, 120), (3, 130) and (4, 140).
    setup(
        db,
        &[
            format!("DELETE FROM {source} WHERE id = 1"),
            format!("INSERT INTO {source} (id, score) VALUES (4, 40)"),
            format!("UPDATE {source} SET score = score + 100"),
        ],
    )
    .await;

    // Ids 2 and 3 match, id 4 is new.
    let result = upsert(table, &source).execute(db).await.unwrap();
    assert_eq!(result.rows_affected, 3);
    assert_eq!(
        rows(db, table).await,
        [(1, 10), (2, 120), (3, 130), (4, 140)]
    );

    let mut returned: Vec<(i64,)> = upsert(table, &source)
        .returning(format!("{table}.id"))
        .build()
        .execute_returning(db)
        .await
        .unwrap();
    returned.sort();
    assert_eq!(returned, [(2,), (3,), (4,)]);
}

// -------------------- Materialized views (PostgreSQL) --------------------

#[cfg(feature = "sqlx-postgres")]
async fn refresh_materialized_view<D>(db: &mut D, table: &str)
where
    D: ExecuteSql + ExecuteSearch + ExecuteCreateView + ExecuteRefreshMaterializedView,
    D::Target: SqlTarget + SupportsMaterializedViews,
{
    let view = format!("{table}_view");
    setup(db, &[format!("DROP MATERIALIZED VIEW IF EXISTS {view}")]).await;
    scores(db, table).await;

    CreateView::new(&view)
        .materialized()
        .as_select(high_scores(table))
        .execute(db)
        .await
        .unwrap();
    setup(
        db,
        &[format!("INSERT INTO {table} (id, score) VALUES (4, 40)")],
    )
    .await;
    assert_eq!(rows(db, &view).await.len(), 2);

    RefreshMaterializedView::new(&view)
        .execute(db)
        .await
        .unwrap();
    assert_eq!(rows(db, &view).await.len(), 3);

    setup(db, &[format!("DELETE FROM {table} WHERE id = 4")]).await;
    RefreshMaterializedView::new(&view)
        .build()
        .execute(db)
        .await
        .unwrap();
    assert_eq!(rows(db, &view).await.len(), 2);
}

// -------------------- Types (PostgreSQL) --------------------

#[cfg(feature = "sqlx-postgres")]
async fn create_type<D>(db: &mut D, name: &str)
where
    D: ExecuteSql + ExecuteCreateType,
    D::Target: SqlTarget + SupportsTypes,
{
    setup(db, &[format!("DROP TYPE IF EXISTS {name}")]).await;

    CreateType::new(name)
        .as_enum(["low", "high"])
        .execute(db)
        .await
        .unwrap();

    assert!(runs(db, format!("SELECT 'high'::{name}")).await);
    assert!(!runs(db, format!("SELECT 'other'::{name}")).await);
}

#[cfg(feature = "sqlx-postgres")]
async fn drop_type<D>(db: &mut D, name: &str)
where
    D: ExecuteSql + ExecuteDropType,
    D::Target: SqlTarget + SupportsTypes,
{
    setup(
        db,
        &[
            format!("DROP TYPE IF EXISTS {name}"),
            format!("CREATE TYPE {name} AS ENUM ('low')"),
        ],
    )
    .await;

    DropType::new(name).execute(db).await.unwrap();
    assert!(!runs(db, format!("SELECT 'low'::{name}")).await);

    DropType::new(name)
        .if_exists()
        .build()
        .execute(db)
        .await
        .unwrap();
}

#[cfg(feature = "sqlx-postgres")]
async fn alter_type<D>(db: &mut D, name: &str)
where
    D: ExecuteSql + ExecuteAlterType,
    D::Target: SqlTarget + SupportsTypes,
{
    setup(
        db,
        &[
            format!("DROP TYPE IF EXISTS {name}"),
            format!("CREATE TYPE {name} AS ENUM ('low')"),
        ],
    )
    .await;

    AlterType::new(name)
        .add_value("high")
        .execute(db)
        .await
        .unwrap();
    AlterType::new(name)
        .add_value("medium")
        .if_not_exists()
        .build()
        .execute(db)
        .await
        .unwrap();

    assert!(runs(db, format!("SELECT 'high'::{name}, 'medium'::{name}")).await);
}

// -------------------- SQLite --------------------

#[cfg(feature = "sqlx-sqlite")]
mod sqlite {
    use ::sqlx::{SqlitePool, sqlite::SqliteConnectOptions, sqlite::SqlitePoolOptions};

    use super::env;

    /// A new database file for each test, behind one connection.
    async fn pool(test: &str) -> SqlitePool {
        let options = SqliteConnectOptions::new()
            .filename(env::sqlite_file(&format!("uniquery_{test}")))
            .create_if_missing(true);

        SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .expect("open the test database")
    }

    macro_rules! tests {
        ($($test:ident),+ $(,)?) => {$(
            #[tokio::test]
            async fn $test() {
                let mut db = pool(stringify!($test)).await;
                super::$test(&mut db, "scores").await;
            }
        )+};
    }

    tests!(
        search,
        insert,
        insert_returning,
        update,
        update_returning,
        delete,
        delete_returning,
        raw_sql,
        create_table,
        drop_table,
        alter_table,
        create_index,
        drop_index,
        create_view,
        drop_view,
    );
}

// -------------------- Server databases --------------------

/// Tests against a shared server, each with names of its own.
#[cfg(any(feature = "sqlx-postgres", feature = "sqlx-mysql"))]
macro_rules! server_tests {
    ($prefix:literal: $($test:ident),+ $(,)?) => {$(
        #[tokio::test]
        async fn $test() {
            if let Some(mut db) = pool().await {
                super::$test(&mut db, concat!($prefix, stringify!($test))).await;
            }
        }
    )+};
}

// -------------------- PostgreSQL --------------------

#[cfg(feature = "sqlx-postgres")]
mod postgres {
    use ::sqlx::{PgPool, postgres::PgPoolOptions};

    use super::env;

    async fn pool() -> Option<PgPool> {
        let url = env::server_url("SQLX_POSTGRES_URL")?;
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .connect(&url)
            .await
            .expect("connect to the test database");

        Some(pool)
    }

    server_tests!("uq_pg_":
        search,
        insert,
        insert_returning,
        update,
        update_returning,
        delete,
        delete_returning,
        merge,
        raw_sql,
        create_table,
        drop_table,
        alter_table,
        create_index,
        drop_index,
        create_view,
        drop_view,
        refresh_materialized_view,
        create_schema,
        drop_schema,
        create_type,
        drop_type,
        alter_type,
    );
}

// -------------------- MySQL --------------------

#[cfg(feature = "sqlx-mysql")]
mod mysql {
    use ::sqlx::{MySqlPool, mysql::MySqlPoolOptions};

    use super::env;

    async fn pool() -> Option<MySqlPool> {
        let url = env::server_url("SQLX_MYSQL_URL")?;
        let pool = MySqlPoolOptions::new()
            .max_connections(1)
            .connect(&url)
            .await
            .expect("connect to the test database");

        Some(pool)
    }

    server_tests!("uq_my_":
        search,
        insert,
        update,
        delete,
        raw_sql,
        create_table,
        drop_table,
        alter_table,
        create_index,
        drop_index,
        create_view,
        drop_view,
        create_schema,
        drop_schema,
    );
}
