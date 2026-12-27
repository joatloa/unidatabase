//! MySQL behaviour shared by the adapters, one function per capability.

use unidatabase::*;

use super::{Queries, assert_violation, count, send, setup};

pub const UUID: &str = "67e55044-10b1-426f-9247-bb680e5fe0c8";

// -------------------- Search --------------------

/// Reads rows, with and without parameters.
pub async fn search<D>(db: &mut D, name: &str)
where
    D: Queries + Context<Target = MySql>,
{
    let table = format!("{name}_people");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INT AUTO_INCREMENT PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
            format!("INSERT INTO {table} (name, age) VALUES ('ada', 36), ('bob', 41)"),
        ],
    )
    .await;

    let sql = format!("SELECT name, age FROM {table} WHERE age > ? ORDER BY name");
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
    D: Queries + Context<Target = MySql>,
{
    let table = format!("{name}_people");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INT AUTO_INCREMENT PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
            format!("INSERT INTO {table} (name, age) VALUES ('ada', 36), ('bob', 41)"),
        ],
    )
    .await;

    let sql = format!("INSERT INTO {table} (name, age) VALUES (?, ?)");
    let inserted = send(db.execute_insert((sql.as_str(), params!["cat", 7])))
        .await
        .unwrap();
    assert_eq!(
        (inserted.rows_affected, inserted.last_insert_id),
        (1, Some(3))
    );

    assert_violation(
        db.execute_insert((sql.as_str(), params!["cat", 8])).await,
        ConstraintKind::Unique,
    );

    // Nothing inserted, so no id is left over from an earlier statement.
    let skipped = db
        .execute_insert(format!("INSERT IGNORE INTO {table} (name) VALUES ('cat')"))
        .await
        .unwrap();
    assert_eq!((skipped.rows_affected, skipped.last_insert_id), (0, None));

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

// -------------------- Update --------------------

/// Changes rows and counts them.
pub async fn update<D>(db: &mut D, name: &str)
where
    D: Queries + Context<Target = MySql>,
{
    let table = format!("{name}_people");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INT AUTO_INCREMENT PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
            format!("INSERT INTO {table} (name, age) VALUES ('ada', 36), ('bob', 41)"),
        ],
    )
    .await;

    let sql = format!("UPDATE {table} SET age = age + ?");
    let updated = send(db.execute_update((sql, params![1]))).await.unwrap();
    assert_eq!(updated.rows_affected, 2);

    let missed = db
        .execute_update(format!("UPDATE {table} SET age = 0 WHERE name = 'nobody'"))
        .await
        .unwrap();
    assert_eq!(missed.rows_affected, 0);

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

// -------------------- Delete --------------------

/// Removes rows and counts them.
pub async fn delete<D>(db: &mut D, name: &str)
where
    D: Queries + Context<Target = MySql>,
{
    let table = format!("{name}_people");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INT AUTO_INCREMENT PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
            format!("INSERT INTO {table} (name, age) VALUES ('ada', 36), ('bob', 41)"),
        ],
    )
    .await;

    let sql = format!("DELETE FROM {table} WHERE name = ?");
    let deleted = send(db.execute_delete((sql, params!["ada"])))
        .await
        .unwrap();
    assert_eq!(deleted.rows_affected, 1);
    assert_eq!(count(db, &table).await, 1);

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

// -------------------- SQL --------------------

/// Runs arbitrary statements, with and without rows.
pub async fn sql<D>(db: &mut D, name: &str)
where
    D: Queries + Context<Target = MySql>,
{
    let table = format!("{name}_people");
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INT AUTO_INCREMENT PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
            format!("INSERT INTO {table} (name, age) VALUES ('ada', 36), ('bob', 41)"),
        ],
    )
    .await;

    let sql = format!("UPDATE {table} SET age = ?");
    let affected = send(db.execute_sql((sql, params![1]))).await.unwrap();
    assert_eq!(affected, 2);

    let rows: Vec<(String,)> = send(db.execute_sql_returning((
        format!("SELECT name FROM {table} WHERE age = ? ORDER BY name"),
        params![1],
    )))
    .await
    .unwrap();
    assert_eq!(rows, [("ada".to_owned(),), ("bob".to_owned(),)]);

    let invalid = db.execute_sql("NOT VALID SQL").await;
    assert_eq!(invalid.unwrap_err().kind(), ErrorKind::Execute);

    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;
}

// -------------------- Tables --------------------

/// Creates a table.
pub async fn create_table<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteCreateTable + Context<Target = MySql>,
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
    D: Queries + ExecuteDropTable + Context<Target = MySql>,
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
    D: Queries + ExecuteAlterTable + Context<Target = MySql>,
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
    D: Queries + ExecuteCreateIndex + Context<Target = MySql>,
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
    D: Queries + ExecuteDropIndex + Context<Target = MySql>,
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

    send(db.execute_drop_index(format!("DROP INDEX {index} ON {table}")))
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
    D: Queries + ExecuteCreateView + Context<Target = MySql>,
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
    D: Queries + ExecuteDropView + Context<Target = MySql>,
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

// -------------------- Schemas --------------------

/// Creates a schema that can hold a table.
pub async fn create_schema<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteCreateSchema + Context<Target = MySql>,
{
    let schema = format!("{name}_created_schema");
    setup(db, &[format!("DROP SCHEMA IF EXISTS {schema}")]).await;

    send(db.execute_create_schema(format!("CREATE SCHEMA {schema}")))
        .await
        .unwrap();

    db.execute_sql(format!("CREATE TABLE {schema}.inside (id INT)"))
        .await
        .unwrap();

    setup(db, &[format!("DROP SCHEMA IF EXISTS {schema}")]).await;
}

/// Drops a schema.
pub async fn drop_schema<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteDropSchema + Context<Target = MySql>,
{
    let schema = format!("{name}_dropped_schema");
    setup(
        db,
        &[
            format!("DROP SCHEMA IF EXISTS {schema}"),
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

// -------------------- Values --------------------

/// Values survive a round trip, and failures are classified.
pub async fn values<D: Queries + Context<Target = MySql>>(db: &mut D, name: &str) {
    let table = format!("{name}_values");
    db.execute_sql(format!("DROP TABLE IF EXISTS {table}"))
        .await
        .unwrap();
    db.execute_sql(format!(
        "CREATE TABLE {table} (flag BOOLEAN, big BIGINT, huge BIGINT UNSIGNED, ratio DOUBLE, \
         label VARCHAR(16) UNIQUE, data BLOB, exact DECIMAL(30, 4), id CHAR(36), born DATE, \
         noon TIME(6), at DATETIME(3), stamp TIMESTAMP(3) NULL)"
    ))
    .await
    .unwrap();

    let exact = "12345678901234567890.1200";
    let insert = format!("INSERT INTO {table} VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)");
    let parameters = params![
        true,
        i64::MIN,
        u64::MAX,
        1.5,
        "é'\";",
        vec![0u8, 255],
        Value::Decimal(exact.into()),
        Value::Uuid(UUID.into()),
        Value::Date("2026-01-02".into()),
        Value::Time("-100:04:05.5".into()),
        Value::Timestamp("2026-01-02 03:04:05.123".into()),
        Value::Timestamp("2026-01-02 03:04:05".into()),
    ];
    send(db.execute_insert((insert.as_str(), parameters)))
        .await
        .unwrap();

    let row = db
        .execute_search::<DynamicRow>(format!("SELECT * FROM {table}"))
        .await
        .unwrap()
        .remove(0);
    assert!(row.try_get::<bool>("flag").unwrap());
    assert_eq!(row.try_get::<i64>("big").unwrap(), i64::MIN);
    assert_eq!(row.try_get::<u64>("huge").unwrap(), u64::MAX);
    assert_eq!(row.try_get::<f64>("ratio").unwrap(), 1.5);
    assert_eq!(row.try_get::<Vec<u8>>("data").unwrap(), [0, 255]);
    for (column, text) in [
        ("label", "é'\";"),
        ("exact", exact),
        ("id", UUID),
        ("born", "2026-01-02"),
        ("noon", "-100:04:05.500000"),
        ("at", "2026-01-02 03:04:05.123"),
        ("stamp", "2026-01-02 03:04:05"),
    ] {
        assert_eq!(row.try_get::<String>(column).unwrap(), text, "{column}");
    }

    let nulls = vec![Value::Null(None); 12];
    db.execute_insert((insert.as_str(), nulls)).await.unwrap();

    let bad = db
        .execute_sql(("SELECT ?", params![Value::Decimal("x".into())]))
        .await;
    assert_eq!(bad.unwrap_err().kind(), ErrorKind::Bind);

    assert_violation(
        db.execute_sql(format!("INSERT INTO {table} (label) VALUES ('q'), ('q')"))
            .await,
        ConstraintKind::Unique,
    );

    db.execute_sql(format!("DROP TABLE {table}")).await.unwrap();
}

// -------------------- Transactions --------------------

async fn add<D: Queries + Context<Target = MySql>>(
    db: &mut D,
    table: &str,
    label: &str,
) -> Result<(), D::Error> {
    let sql = format!("INSERT INTO {table} (label) VALUES (?)");
    db.execute_insert((sql, params![label])).await?;

    Ok(())
}

/// Commit, rollback and a nested transaction rolling back on its own.
///
/// Uses a temporary table, whose DDL does not commit an outer transaction, so
/// the executor must keep to one connection.
pub async fn transactions<D>(db: &mut D, name: &str)
where
    D: Queries + Transactionable + Context<Target = MySql>,
    D::Transaction: Queries + Transactionable,
    <D::Transaction as Transactionable>::Transaction: Queries,
{
    let table = format!("{name}_transactions");
    db.execute_sql(format!("DROP TEMPORARY TABLE IF EXISTS {table}"))
        .await
        .unwrap();
    db.execute_sql(format!(
        "CREATE TEMPORARY TABLE {table} (label VARCHAR(32) NOT NULL)"
    ))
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

    db.execute_sql(format!("DROP TEMPORARY TABLE {table}"))
        .await
        .unwrap();
}

// -------------------- Migrations --------------------

/// A script of several statements runs, and a failing one is not recorded.
pub async fn failed_migration<D>(db: &mut D, name: &str)
where
    D: Queries + ExecuteMigration + Context<Target = MySql>,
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

    // MySQL committed the table before the script failed.
    db.execute_sql(format!("SELECT * FROM {partial}"))
        .await
        .unwrap();

    assert_eq!(migrator.rollback(db).await.unwrap(), Some(good.id));

    db.execute_sql(format!("DROP TABLE IF EXISTS {partial}"))
        .await
        .unwrap();
}
