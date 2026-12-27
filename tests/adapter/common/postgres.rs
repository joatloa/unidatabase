//! PostgreSQL behaviour shared by the adapters, one function per capability.

use unidatabase::*;

use super::{Queries, assert_violation, count, send, setup};

pub const UUID: &str = "67e55044-10b1-426f-9247-bb680e5fe0c8";

// -------------------- Search --------------------

/// Reads rows, with and without parameters.
pub async fn search<D>(db: &mut D, name: &str)
where
    D: Queries + Context<Target = Postgres>,
{
    let table = format!("{name}_people");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id SERIAL PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
            format!("INSERT INTO {table} (name, age) VALUES ('ada', 36), ('bob', 41)"),
        ],
    )
    .await;

    let sql = format!("SELECT name, age FROM {table} WHERE age > $1 ORDER BY name");
    let rows: Vec<(String, i32)> = send(db.execute_search((sql.as_str(), params![30])))
        .await
        .unwrap();
    assert_eq!(rows, [("ada".to_owned(), 36), ("bob".to_owned(), 41)]);

    let none: Vec<DynamicRow> = db.execute_search((sql, params![99])).await.unwrap();
    assert!(none.is_empty());

    let wrong = db
        .execute_search::<(i64,)>(format!("SELECT name FROM {table}"))
        .await;
    assert_eq!(wrong.unwrap_err().kind(), ErrorKind::Decode);

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

// -------------------- Insert --------------------

/// Adds rows and reports the generated id where there is one.
pub async fn insert<D>(db: &mut D, name: &str)
where
    D: Queries + Context<Target = Postgres>,
{
    let table = format!("{name}_people");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id SERIAL PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
            format!("INSERT INTO {table} (name, age) VALUES ('ada', 36), ('bob', 41)"),
        ],
    )
    .await;

    let sql = format!("INSERT INTO {table} (name, age) VALUES ($1, $2)");
    let inserted = send(db.execute_insert((sql.as_str(), params!["cat", 7])))
        .await
        .unwrap();
    assert_eq!((inserted.rows_affected, inserted.last_insert_id), (1, None));

    assert_violation(
        db.execute_insert((sql.as_str(), params!["cat", 8])).await,
        ConstraintKind::Unique,
    );

    // Nothing inserted, so no id is left over from an earlier statement.
    let skipped = db
        .execute_insert(format!(
            "INSERT INTO {table} (name) VALUES ('cat') ON CONFLICT DO NOTHING"
        ))
        .await
        .unwrap();
    assert_eq!((skipped.rows_affected, skipped.last_insert_id), (0, None));

    let returned: Vec<(String, i32)> = send(db.execute_insert_returning((
        format!("INSERT INTO {table} (name, age) VALUES ($1, $2) RETURNING name, age"),
        params!["dan", 12],
    )))
    .await
    .unwrap();
    assert_eq!(returned, [("dan".to_owned(), 12)]);

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

// -------------------- Update --------------------

/// Changes rows and counts them.
pub async fn update<D>(db: &mut D, name: &str)
where
    D: Queries + Context<Target = Postgres>,
{
    let table = format!("{name}_people");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id SERIAL PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
            format!("INSERT INTO {table} (name, age) VALUES ('ada', 36), ('bob', 41)"),
        ],
    )
    .await;

    let sql = format!("UPDATE {table} SET age = age + $1");
    let updated = send(db.execute_update((sql, params![1]))).await.unwrap();
    assert_eq!(updated.rows_affected, 2);

    let missed = db
        .execute_update(format!("UPDATE {table} SET age = 0 WHERE name = 'nobody'"))
        .await
        .unwrap();
    assert_eq!(missed.rows_affected, 0);

    let returned: Vec<(i32,)> = send(db.execute_update_returning(format!(
        "UPDATE {table} SET age = 50 WHERE name = 'ada' RETURNING age"
    )))
    .await
    .unwrap();
    assert_eq!(returned, [(50,)]);

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

// -------------------- Delete --------------------

/// Removes rows and counts them.
pub async fn delete<D>(db: &mut D, name: &str)
where
    D: Queries + Context<Target = Postgres>,
{
    let table = format!("{name}_people");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id SERIAL PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
            format!("INSERT INTO {table} (name, age) VALUES ('ada', 36), ('bob', 41)"),
        ],
    )
    .await;

    let sql = format!("DELETE FROM {table} WHERE name = $1");
    let deleted = send(db.execute_delete((sql, params!["ada"])))
        .await
        .unwrap();
    assert_eq!(deleted.rows_affected, 1);

    let returned: Vec<(String,)> =
        send(db.execute_delete_returning(format!("DELETE FROM {table} RETURNING name")))
            .await
            .unwrap();
    assert_eq!(returned, [("bob".to_owned(),)]);
    assert_eq!(count(db, &table).await, 0);

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

// -------------------- SQL --------------------

/// Runs arbitrary statements, with and without rows.
pub async fn sql<D>(db: &mut D, name: &str)
where
    D: Queries + Context<Target = Postgres>,
{
    let table = format!("{name}_people");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id SERIAL PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
            format!("INSERT INTO {table} (name, age) VALUES ('ada', 36), ('bob', 41)"),
        ],
    )
    .await;

    let sql = format!("UPDATE {table} SET age = $1");
    let affected = send(db.execute_sql((sql, params![1]))).await.unwrap();
    assert_eq!(affected, 2);

    let rows: Vec<(String,)> = send(db.execute_sql_returning((
        format!("SELECT name FROM {table} WHERE age = $1 ORDER BY name"),
        params![1],
    )))
    .await
    .unwrap();
    assert_eq!(rows, [("ada".to_owned(),), ("bob".to_owned(),)]);

    let invalid = db.execute_sql("NOT VALID SQL").await;
    assert_eq!(invalid.unwrap_err().kind(), ErrorKind::Execute);

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

// -------------------- Merge --------------------

/// Inserts and updates in one statement.
pub async fn merge<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteMerge + Context<Target = Postgres>,
{
    let target = format!("{name}_stock");
    let source = format!("{name}_delivery");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {target}"),
            format!("DROP TABLE IF EXISTS {source}"),
            format!("CREATE TABLE {target} (id INT PRIMARY KEY, amount INT)"),
            format!("CREATE TABLE {source} (id INT PRIMARY KEY, amount INT)"),
            format!("INSERT INTO {target} VALUES (1, 10)"),
            format!("INSERT INTO {source} VALUES (1, 5), (2, 7)"),
        ],
    )
    .await;

    let merge = format!(
        "MERGE INTO {target} AS t USING {source} AS s ON t.id = s.id
         WHEN MATCHED THEN UPDATE SET amount = t.amount + s.amount
         WHEN NOT MATCHED THEN INSERT (id, amount) VALUES (s.id, s.amount)"
    );
    let merged = send(db.execute_merge(merge.as_str())).await.unwrap();
    assert_eq!(merged.rows_affected, 2);

    // `RETURNING` on `MERGE` needs PostgreSQL 17.
    let mut returned: Vec<(String, i32, i32)> = send(
        db.execute_merge_returning(format!("{merge} RETURNING merge_action(), t.id, t.amount")),
    )
    .await
    .unwrap();
    returned.sort_by_key(|row| row.1);
    assert_eq!(
        returned,
        [("UPDATE".to_owned(), 1, 20), ("UPDATE".to_owned(), 2, 14)]
    );

    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {target}"),
            format!("DROP TABLE IF EXISTS {source}"),
        ],
    )
    .await;
}

// -------------------- Tables --------------------

/// Creates a table.
pub async fn create_table<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteCreateTable + Context<Target = Postgres>,
{
    let table = format!("{name}_created");
    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;

    send(db.execute_create_table(format!("CREATE TABLE {table} (id INT PRIMARY KEY)")))
        .await
        .unwrap();

    assert_eq!(count(db, &table).await, 0);
    let again = db
        .execute_create_table(format!("CREATE TABLE {table} (id INT)"))
        .await;
    assert!(again.is_err());

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

/// Drops a table.
pub async fn drop_table<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteDropTable + Context<Target = Postgres>,
{
    let table = format!("{name}_dropped");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INT)"),
        ],
    )
    .await;

    send(db.execute_drop_table(format!("DROP TABLE {table}")))
        .await
        .unwrap();

    let gone = db.execute_sql(format!("SELECT * FROM {table}")).await;
    assert!(gone.is_err());
}

/// Adds a column to a table.
pub async fn alter_table<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteAlterTable + Context<Target = Postgres>,
{
    let table = format!("{name}_altered");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INT)"),
            format!("INSERT INTO {table} VALUES (1)"),
        ],
    )
    .await;

    send(db.execute_alter_table(format!(
        "ALTER TABLE {table} ADD COLUMN label VARCHAR(8) DEFAULT 'new'"
    )))
    .await
    .unwrap();

    let rows: Vec<(i32, String)> = db
        .execute_search(format!("SELECT id, label FROM {table}"))
        .await
        .unwrap();
    assert_eq!(rows, [(1, "new".to_owned())]);

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

// -------------------- Indexes --------------------

/// Creates an index, seen through its uniqueness.
pub async fn create_index<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteCreateIndex + Context<Target = Postgres>,
{
    let table = format!("{name}_indexed");
    let index = format!("{name}_unique_index");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INT)"),
        ],
    )
    .await;

    send(db.execute_create_index(format!("CREATE UNIQUE INDEX {index} ON {table} (id)")))
        .await
        .unwrap();

    let sql = format!("INSERT INTO {table} VALUES (1)");
    db.execute_insert(sql.as_str()).await.unwrap();
    assert_violation(
        db.execute_insert(sql.as_str()).await,
        ConstraintKind::Unique,
    );

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

/// Drops an index.
pub async fn drop_index<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteDropIndex + Context<Target = Postgres>,
{
    let table = format!("{name}_unindexed");
    let index = format!("{name}_removed_index");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INT)"),
            format!("CREATE UNIQUE INDEX {index} ON {table} (id)"),
        ],
    )
    .await;

    send(db.execute_drop_index(format!("DROP INDEX {index}")))
        .await
        .unwrap();

    // Duplicates are allowed again.
    db.execute_insert(format!("INSERT INTO {table} VALUES (1), (1)"))
        .await
        .unwrap();

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

// -------------------- Views --------------------

/// Creates a view.
pub async fn create_view<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteCreateView + Context<Target = Postgres>,
{
    let table = format!("{name}_viewed");
    let view = format!("{name}_a_view");
    setup(
        db,
        &[
            format!("DROP VIEW IF EXISTS {view}"),
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INT)"),
            format!("INSERT INTO {table} VALUES (1), (2)"),
        ],
    )
    .await;

    send(db.execute_create_view(format!(
        "CREATE VIEW {view} AS SELECT id FROM {table} WHERE id > 1"
    )))
    .await
    .unwrap();

    assert_eq!(count(db, &view).await, 1);

    setup(
        db,
        &[
            format!("DROP VIEW IF EXISTS {view}"),
            format!("DROP TABLE IF EXISTS {table}"),
        ],
    )
    .await;
}

/// Drops a view.
pub async fn drop_view<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteDropView + Context<Target = Postgres>,
{
    let table = format!("{name}_unviewed");
    let view = format!("{name}_removed_view");
    setup(
        db,
        &[
            format!("DROP VIEW IF EXISTS {view}"),
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INT)"),
            format!("INSERT INTO {table} VALUES (1), (2)"),
            format!("CREATE VIEW {view} AS SELECT id FROM {table}"),
        ],
    )
    .await;

    send(db.execute_drop_view(format!("DROP VIEW {view}")))
        .await
        .unwrap();

    let gone = db.execute_sql(format!("SELECT * FROM {view}")).await;
    assert!(gone.is_err());

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

/// Brings a materialized view up to date.
pub async fn refresh_materialized_view<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteRefreshMaterializedView + Context<Target = Postgres>,
{
    let table = format!("{name}_materialized");
    let view = format!("{name}_snapshot");
    setup(
        db,
        &[
            format!("DROP MATERIALIZED VIEW IF EXISTS {view}"),
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INT)"),
            format!("CREATE MATERIALIZED VIEW {view} AS SELECT id FROM {table}"),
            format!("INSERT INTO {table} VALUES (1)"),
        ],
    )
    .await;

    assert_eq!(count(db, &view).await, 0);

    send(db.execute_refresh_materialized_view(format!("REFRESH MATERIALIZED VIEW {view}")))
        .await
        .unwrap();

    assert_eq!(count(db, &view).await, 1);

    setup(
        db,
        &[
            format!("DROP MATERIALIZED VIEW IF EXISTS {view}"),
            format!("DROP TABLE IF EXISTS {table}"),
        ],
    )
    .await;
}

// -------------------- Schemas --------------------

/// Creates a schema that can hold a table.
pub async fn create_schema<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteCreateSchema + Context<Target = Postgres>,
{
    let schema = format!("{name}_created_schema");
    setup(db, &[format!("DROP SCHEMA IF EXISTS {schema} CASCADE")]).await;

    send(db.execute_create_schema(format!("CREATE SCHEMA {schema}")))
        .await
        .unwrap();

    db.execute_sql(format!("CREATE TABLE {schema}.inside (id INT)"))
        .await
        .unwrap();

    setup(db, &[format!("DROP SCHEMA IF EXISTS {schema} CASCADE")]).await;
}

/// Drops a schema.
pub async fn drop_schema<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteDropSchema + Context<Target = Postgres>,
{
    let schema = format!("{name}_dropped_schema");
    setup(
        db,
        &[
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
        ],
    )
    .await;

    send(db.execute_drop_schema(format!("DROP SCHEMA {schema}")))
        .await
        .unwrap();

    let gone = db
        .execute_sql(format!("CREATE TABLE {schema}.inside (id INT)"))
        .await;
    assert!(gone.is_err());
}

// -------------------- Types --------------------

/// Creates an enum type.
pub async fn create_type<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteCreateType + Context<Target = Postgres>,
{
    let kind = format!("{name}_created_type");
    setup(db, &[format!("DROP TYPE IF EXISTS {kind}")]).await;

    send(db.execute_create_type(format!("CREATE TYPE {kind} AS ENUM ('a', 'b')")))
        .await
        .unwrap();

    let rows: Vec<(String,)> = db
        .execute_search(format!("SELECT 'b'::{kind}::text"))
        .await
        .unwrap();
    assert_eq!(rows, [("b".to_owned(),)]);

    setup(db, &[format!("DROP TYPE IF EXISTS {kind}")]).await;
}

/// Drops a type.
pub async fn drop_type<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteDropType + Context<Target = Postgres>,
{
    let kind = format!("{name}_dropped_type");
    setup(
        db,
        &[
            format!("DROP TYPE IF EXISTS {kind}"),
            format!("CREATE TYPE {kind} AS ENUM ('a')"),
        ],
    )
    .await;

    send(db.execute_drop_type(format!("DROP TYPE {kind}")))
        .await
        .unwrap();

    let gone = db.execute_sql(format!("SELECT 'a'::{kind}::text")).await;
    assert!(gone.is_err());
}

/// Adds a value to an enum type.
pub async fn alter_type<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteAlterType + Context<Target = Postgres>,
{
    let kind = format!("{name}_altered_type");
    setup(
        db,
        &[
            format!("DROP TYPE IF EXISTS {kind}"),
            format!("CREATE TYPE {kind} AS ENUM ('a')"),
        ],
    )
    .await;

    send(db.execute_alter_type(format!("ALTER TYPE {kind} ADD VALUE 'b'")))
        .await
        .unwrap();

    let rows: Vec<(String,)> = db
        .execute_search(format!("SELECT 'b'::{kind}::text"))
        .await
        .unwrap();
    assert_eq!(rows, [("b".to_owned(),)]);

    setup(db, &[format!("DROP TYPE IF EXISTS {kind}")]).await;
}

// -------------------- Values --------------------

/// Every value variant binds and reads back, typed and untyped `NULL`s too.
pub async fn values<D: Queries + Context<Target = Postgres>>(db: &mut D, name: &str) {
    let table = format!("{name}_values");
    db.execute_sql(format!("DROP TABLE IF EXISTS {table}"))
        .await
        .unwrap();
    db.execute_sql(format!(
        "CREATE TABLE {table} (flag BOOL, big INT8, ratio FLOAT8, label TEXT UNIQUE, data BYTEA, \
         exact NUMERIC, id UUID, doc JSONB, born DATE, noon TIME, at TIMESTAMP, \
         zoned TIMESTAMPTZ, huge NUMERIC, wide NUMERIC)"
    ))
    .await
    .unwrap();

    let exact = "12345678901234567890.1200";
    let document = r#"{"big": 123456789012345678901234567890}"#;
    let insert = format!(
        "INSERT INTO {table} VALUES \
         ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)"
    );
    let parameters = params![
        true,
        i64::MIN,
        1.5,
        "a",
        vec![0u8, 255],
        Value::Decimal(exact.into()),
        Value::Uuid(UUID.into()),
        Value::Json(document.into()),
        Value::Date("2026-01-02".into()),
        Value::Time("03:04:05.5".into()),
        Value::Timestamp("2026-01-02 03:04:05.123".into()),
        Value::TimestampTz("2026-01-02 03:04:05+02:00".into()),
        u64::MAX,
        i128::MIN,
    ];
    send(db.execute_insert((insert.as_str(), parameters)))
        .await
        .unwrap();

    let row = db
        .execute_search::<DynamicRow>(format!("SELECT * FROM {table}"))
        .await
        .unwrap()
        .remove(0);
    assert_eq!(
        row.values(),
        [
            Value::Bool(true),
            Value::Int(i64::MIN),
            Value::Float(1.5),
            Value::Text("a".into()),
            Value::Bytes(vec![0, 255]),
            Value::Decimal(exact.into()),
            Value::Uuid(UUID.into()),
            Value::Json(document.into()),
            Value::Date("2026-01-02".into()),
            Value::Time("03:04:05.500".into()),
            Value::Timestamp("2026-01-02 03:04:05.123".into()),
            Value::TimestampTz("2026-01-02 01:04:05+00:00".into()),
            Value::Decimal(u64::MAX.to_string()),
            Value::Decimal(i128::MIN.to_string()),
        ]
    );

    // Typed and untyped `NULL`s, and the same text with changing types.
    use ValueType::*;
    for (column, kind) in [
        ("flag", Bool),
        ("big", Int),
        ("ratio", Float),
        ("label", Text),
        ("data", Bytes),
        ("exact", Decimal),
        ("id", Uuid),
        ("doc", Json),
        ("born", Date),
        ("noon", Time),
        ("at", Timestamp),
        ("zoned", TimestampTz),
        ("huge", UInt),
        ("wide", BigInt),
    ] {
        let update = format!("UPDATE {table} SET {column} = $1");

        for value in [
            Value::Null(None),
            Value::Null(Some(kind)),
            Value::Null(None),
        ] {
            db.execute_update((update.as_str(), vec![value]))
                .await
                .unwrap();
        }
    }
    for value in [
        Value::Int(1),
        Value::from("x"),
        Value::Null(None),
        Value::Int(1),
    ] {
        db.execute_search::<DynamicRow>(("SELECT $1", vec![value]))
            .await
            .unwrap();
    }

    for bad in [
        Value::Decimal("x".into()),
        Value::Uuid("x".into()),
        Value::Json("{".into()),
        Value::Date("x".into()),
    ] {
        let result = db.execute_sql(("SELECT $1", vec![bad])).await;
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Bind);
    }

    let array = db.execute_search::<DynamicRow>("SELECT ARRAY[1]").await;
    assert_eq!(array.unwrap_err().kind(), ErrorKind::Unsupported);

    db.execute_sql(format!("UPDATE {table} SET label = 'a'"))
        .await
        .unwrap();
    assert_violation(
        db.execute_sql(format!("INSERT INTO {table} (label) VALUES ('a')"))
            .await,
        ConstraintKind::Unique,
    );

    db.execute_sql(format!("DROP TABLE {table}")).await.unwrap();
}

/// `NUMERIC` is rendered by this crate, so compare it with the server's text.
pub async fn numeric_text<D: Queries + Context<Target = Postgres>>(db: &mut D) {
    for number in [
        "0",
        "0.00",
        "-1",
        "1.50",
        "10000",
        "100000000",
        "123456789.000100",
        "0.00000001",
        "-0.000012300",
        "99999999999999999999.99999999999999999999",
        "10000.0001",
        "1e-30",
        "1e30",
        "NaN",
        "Infinity",
        "-Infinity",
    ] {
        let sql = format!("SELECT '{number}'::numeric, '{number}'::numeric::text");
        let (value, text) = db
            .execute_search::<(Value, String)>(sql)
            .await
            .unwrap()
            .remove(0);

        assert_eq!(value, Value::Decimal(text), "{number}");
    }
}

// -------------------- Transactions --------------------

async fn add<D: Queries + Context<Target = Postgres>>(
    db: &mut D,
    table: &str,
    label: &str,
) -> Result<(), D::Error> {
    let sql = format!("INSERT INTO {table} (label) VALUES ($1)");
    db.execute_insert((sql, params![label])).await?;

    Ok(())
}

/// Commit, rollback and a nested transaction rolling back on its own.
pub async fn transactions<D>(db: &mut D, name: &str)
where
    D: Queries + Transactionable + Context<Target = Postgres>,
    D::Transaction: Queries + Transactionable,
    <D::Transaction as Transactionable>::Transaction: Queries,
{
    let table = format!("{name}_transactions");
    db.execute_sql(format!("DROP TABLE IF EXISTS {table}"))
        .await
        .unwrap();
    db.execute_sql(format!("CREATE TABLE {table} (label VARCHAR(32) NOT NULL)"))
        .await
        .unwrap();

    let inner_table = table.clone();
    send(db.transaction(|tx| {
        Box::pin(async move {
            add(tx, &inner_table, "committed").await?;

            let nested_table = inner_table.clone();
            let nested: Result<(), D::Error> = tx
                .transaction(|tx| {
                    Box::pin(async move {
                        add(tx, &nested_table, "nested").await?;
                        tx.execute_sql("NOT VALID SQL").await?;
                        Ok(())
                    })
                })
                .await;
            assert!(nested.is_err());

            add(tx, &inner_table, "also committed").await
        })
    }))
    .await
    .unwrap();

    let inner_table = table.clone();
    let failed: Result<(), D::Error> = db
        .transaction(|tx| {
            Box::pin(async move {
                add(tx, &inner_table, "rolled back").await?;
                tx.execute_sql("NOT VALID SQL").await?;
                Ok(())
            })
        })
        .await;
    assert!(failed.is_err());

    let labels: Vec<(String,)> = db
        .execute_search(format!("SELECT label FROM {table} ORDER BY label"))
        .await
        .unwrap();
    assert_eq!(
        labels,
        [("also committed".to_owned(),), ("committed".to_owned(),)]
    );

    db.execute_sql(format!("DROP TABLE {table}")).await.unwrap();
}

// -------------------- Migrations --------------------

/// A script of several statements runs, and a failing one is not recorded.
pub async fn failed_migration<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteMigration + Context<Target = Postgres>,
{
    let table = format!("{name}_scripted");
    let partial = format!("{name}_partial");

    let good = Migration {
        id: format!("{name}_good"),
        up: format!(
            "CREATE TABLE {table} (label VARCHAR(8) DEFAULT ';');
             INSERT INTO {table} (label) VALUES ('a;b');"
        ),
        down: Some(format!("DROP TABLE IF EXISTS {table}")),
    };
    let bad = Migration {
        id: format!("{name}_bad"),
        up: format!("CREATE TABLE {partial} (x INT); NOT VALID SQL"),
        down: None,
    };

    db.rollback_migration(&good).await.unwrap();
    db.execute_sql(format!("DROP TABLE IF EXISTS {partial}"))
        .await
        .unwrap();
    let migrator = Migrator::new(vec![good.clone(), bad.clone()]).unwrap();

    assert!(send(migrator.run(db)).await.is_err());

    let applied = db.applied_migrations().await.unwrap();
    assert!(applied.contains(&good.id));
    assert!(!applied.contains(&bad.id));

    // The schema change of the failed migration was rolled back with it.
    assert!(
        db.execute_sql(format!("SELECT * FROM {partial}"))
            .await
            .is_err()
    );

    assert_eq!(migrator.rollback(db).await.unwrap(), Some(good.id));

    db.execute_sql(format!("DROP TABLE IF EXISTS {partial}"))
        .await
        .unwrap();
}
