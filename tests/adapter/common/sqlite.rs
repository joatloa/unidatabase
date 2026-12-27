//! SQLite behaviour shared by the adapters, one function per capability.

use unidatabase::*;

use super::{Queries, assert_violation, count, send, setup};

// -------------------- Search --------------------

/// Reads rows, with and without parameters.
pub async fn search<D>(db: &mut D)
where
    D: Queries + Context<Target = Sqlite>,
{
    let table = "people";
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INTEGER PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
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
}

// -------------------- Insert --------------------

/// Adds rows and reports the generated id where there is one.
pub async fn insert<D>(db: &mut D)
where
    D: Queries + Context<Target = Sqlite>,
{
    let table = "people";
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INTEGER PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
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
        .execute_insert(format!(
            "INSERT OR IGNORE INTO {table} (name) VALUES ('cat')"
        ))
        .await
        .unwrap();
    assert_eq!((skipped.rows_affected, skipped.last_insert_id), (0, None));

    // An upsert that only updates inserts nothing either.
    db.execute_sql("CREATE TABLE other (id INTEGER PRIMARY KEY)")
        .await
        .unwrap();
    db.execute_insert("INSERT INTO other (id) VALUES (99)")
        .await
        .unwrap();
    let updated = db
        .execute_insert(format!(
            "INSERT INTO {table} (name) VALUES ('cat') ON CONFLICT (name) DO UPDATE SET age = 9"
        ))
        .await
        .unwrap();
    assert_eq!((updated.rows_affected, updated.last_insert_id), (1, None));

    db.execute_sql("CREATE TABLE no_rowid (name TEXT PRIMARY KEY) WITHOUT ROWID")
        .await
        .unwrap();
    let no_rowid = db
        .execute_insert("INSERT INTO no_rowid (name) VALUES ('ada')")
        .await
        .unwrap();
    assert_eq!((no_rowid.rows_affected, no_rowid.last_insert_id), (1, None));

    let returned: Vec<(String, i32)> = send(db.execute_insert_returning((
        format!("INSERT INTO {table} (name, age) VALUES (?, ?) RETURNING name, age"),
        params!["dan", 12],
    )))
    .await
    .unwrap();
    assert_eq!(returned, [("dan".to_owned(), 12)]);
}

// -------------------- Update --------------------

/// Changes rows and counts them.
pub async fn update<D>(db: &mut D)
where
    D: Queries + Context<Target = Sqlite>,
{
    let table = "people";
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INTEGER PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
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

    let returned: Vec<(i32,)> = send(db.execute_update_returning(format!(
        "UPDATE {table} SET age = 50 WHERE name = 'ada' RETURNING age"
    )))
    .await
    .unwrap();
    assert_eq!(returned, [(50,)]);
}

// -------------------- Delete --------------------

/// Removes rows and counts them.
pub async fn delete<D>(db: &mut D)
where
    D: Queries + Context<Target = Sqlite>,
{
    let table = "people";
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INTEGER PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
            format!("INSERT INTO {table} (name, age) VALUES ('ada', 36), ('bob', 41)"),
        ],
    )
    .await;

    let sql = format!("DELETE FROM {table} WHERE name = ?");
    let deleted = send(db.execute_delete((sql, params!["ada"])))
        .await
        .unwrap();
    assert_eq!(deleted.rows_affected, 1);

    let returned: Vec<(String,)> =
        send(db.execute_delete_returning(format!("DELETE FROM {table} RETURNING name")))
            .await
            .unwrap();
    assert_eq!(returned, [("bob".to_owned(),)]);
    assert_eq!(count(db, table).await, 0);
}

// -------------------- SQL --------------------

/// Runs arbitrary statements, with and without rows.
pub async fn sql<D>(db: &mut D)
where
    D: Queries + Context<Target = Sqlite>,
{
    let table = "people";
    setup(
        db,
        &[
            format!("DROP TABLE IF EXISTS {table}"),
            format!("CREATE TABLE {table} (id INTEGER PRIMARY KEY, name VARCHAR(32) NOT NULL UNIQUE, age INT)"),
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
}

// -------------------- Tables --------------------

/// Creates a table.
pub async fn create_table<D>(db: &mut D)
where
    D: Queries + ExecuteCreateTable + Context<Target = Sqlite>,
{
    let table = "created";
    setup(db, &[format!("DROP TABLE IF EXISTS {table}")]).await;

    send(db.execute_create_table(format!("CREATE TABLE {table} (id INT PRIMARY KEY)")))
        .await
        .unwrap();

    assert_eq!(count(db, table).await, 0);
    let again = db
        .execute_create_table(format!("CREATE TABLE {table} (id INT)"))
        .await;
    assert!(again.is_err());
}

/// Drops a table.
pub async fn drop_table<D>(db: &mut D)
where
    D: Queries + ExecuteDropTable + Context<Target = Sqlite>,
{
    let table = "dropped";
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
pub async fn alter_table<D>(db: &mut D)
where
    D: Queries + ExecuteAlterTable + Context<Target = Sqlite>,
{
    let table = "altered";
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
}

// -------------------- Indexes --------------------

/// Creates an index, seen through its uniqueness.
pub async fn create_index<D>(db: &mut D)
where
    D: Queries + ExecuteCreateIndex + Context<Target = Sqlite>,
{
    let table = "indexed";
    let index = "unique_index";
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
}

/// Drops an index.
pub async fn drop_index<D>(db: &mut D)
where
    D: Queries + ExecuteDropIndex + Context<Target = Sqlite>,
{
    let table = "unindexed";
    let index = "removed_index";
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
}

// -------------------- Views --------------------

/// Creates a view.
pub async fn create_view<D>(db: &mut D)
where
    D: Queries + ExecuteCreateView + Context<Target = Sqlite>,
{
    let table = "viewed";
    let view = "a_view";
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

    assert_eq!(count(db, view).await, 1);
}

/// Drops a view.
pub async fn drop_view<D>(db: &mut D)
where
    D: Queries + ExecuteDropView + Context<Target = Sqlite>,
{
    let table = "unviewed";
    let view = "removed_view";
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
}

// -------------------- Values --------------------

/// Values survive a round trip, and violations are classified.
pub async fn values<D: Queries + Context<Target = Sqlite>>(db: &mut D) {
    for sql in [
        "PRAGMA foreign_keys = ON",
        "CREATE TABLE parents (id INTEGER PRIMARY KEY)",
        "CREATE TABLE items (flag BOOLEAN, big INTEGER, ratio REAL, label TEXT UNIQUE, \
         data BLOB, born DATE, at DATETIME, parent INTEGER REFERENCES parents (id), \
         required TEXT NOT NULL DEFAULT '', positive INTEGER CHECK (positive > 0))",
    ] {
        db.execute_sql(sql).await.unwrap();
    }

    let insert = "INSERT INTO items (flag, big, ratio, label, data, born, at) \
                  VALUES (?, ?, ?, ?, ?, ?, ?)";
    db.execute_insert((
        insert,
        params![
            true,
            i64::MIN,
            1.5,
            "é'\";",
            vec![0u8, 255],
            Value::Date("2026-01-02".into()),
            Value::Timestamp("2026-01-02 03:04:05.123".into()),
        ],
    ))
    .await
    .unwrap();

    let row = db
        .execute_search::<DynamicRow>("SELECT * FROM items")
        .await
        .unwrap()
        .remove(0);
    assert!(row.try_get::<bool>("flag").unwrap());
    assert_eq!(row.try_get::<i64>("big").unwrap(), i64::MIN);
    assert_eq!(row.try_get::<f64>("ratio").unwrap(), 1.5);
    assert_eq!(row.try_get::<String>("label").unwrap(), "é'\";");
    assert_eq!(row.try_get::<Vec<u8>>("data").unwrap(), [0, 255]);
    assert_eq!(row.try_get::<String>("born").unwrap(), "2026-01-02");
    assert_eq!(
        row.try_get::<String>("at").unwrap(),
        "2026-01-02 03:04:05.123"
    );
    assert_eq!(row.try_get::<Option<i64>>("parent").unwrap(), None);

    let too_big = db.execute_sql(("SELECT ?", params![u64::MAX])).await;
    assert_eq!(too_big.unwrap_err().kind(), ErrorKind::Unsupported);

    for (sql, constraint) in [
        (
            "INSERT INTO items (label) VALUES ('é''\";')",
            ConstraintKind::Unique,
        ),
        (
            "INSERT INTO items (parent) VALUES (7)",
            ConstraintKind::ForeignKey,
        ),
        (
            "INSERT INTO items (required) VALUES (NULL)",
            ConstraintKind::NotNull,
        ),
        (
            "INSERT INTO items (positive) VALUES (0)",
            ConstraintKind::Check,
        ),
    ] {
        assert_violation(db.execute_sql(sql).await, constraint);
    }
}

// -------------------- Transactions --------------------

async fn add<D: Queries + Context<Target = Sqlite>>(
    db: &mut D,
    table: &str,
    label: &str,
) -> Result<(), D::Error> {
    let sql = format!("INSERT INTO {table} (label) VALUES (?)");
    db.execute_insert((sql, params![label])).await?;

    Ok(())
}

/// Commit, rollback and a nested transaction rolling back on its own.
pub async fn transactions<D>(db: &mut D, name: &str)
where
    D: Queries + Transactionable + Context<Target = Sqlite>,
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
    D: Queries + ExecuteMigration + Context<Target = Sqlite>,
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
