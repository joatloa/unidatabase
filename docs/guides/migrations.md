---
title: Migrations
description: Create and change the tables of your library, once and in order.
icon: layers
---

A migration is a script that changes the tables of a database. `Migrator` runs those that a database hasn't seen yet, and remembers them.

```rust
use unidatabase::{ExecuteMigration, Migration, MigrationError, MigrationHistory, Migrator};

fn migrator() -> Result<Migrator, MigrationError> {
    let migrations = vec![
        Migration::new("0001_users", "CREATE TABLE users (id INTEGER PRIMARY KEY)")
            .with_down("DROP TABLE users"),
        Migration::new("0002_names", "ALTER TABLE users ADD COLUMN name TEXT"),
    ];

    Ok(Migrator::new(migrations)?.with_history(MigrationHistory::new("my_library_migrations")?))
}

async fn start<D: ExecuteMigration>(db: &mut D) -> Result<(), D::Error> {
    migrator().expect("the IDs are valid").run(db).await
}
```

Each has an ID that never changes, the script to apply it, and optionally one to undo it. They run in the order of the list, so add new ones at the end.

## What `run` does

<Diagram title="What run does">

```mermaid
flowchart LR
  lock["Take<br/>the lock"] --> same{"Old scripts<br/>unchanged?"}
  same -->|yes| run["Run what<br/>is new"] --> record["Record it<br/>and unlock"]
  same -->|no| stop["Stop with<br/>an error"]
```

</Diagram>

- **Several servers can start at once.** A lock in the database makes the others wait, and each migration still runs once.
- **Applied migrations must not be edited.** If a script has changed since it ran, `run` stops before doing anything. Write a new migration instead.

## Give your library its own table

Applied migrations are recorded in a table, by default `__unidatabase_migrations`. A library should use another name, as above. Otherwise its migrations get mixed up with those of the application or other libraries.

## Undo the last one

`rollback` runs the `down` script of the latest applied migration that has one, and returns its ID. `pending` lists what hasn't run yet.

## Use tables that already exist

If another tool created the tables, record the migration as done without running it:

```rust
use unidatabase::{ExecuteMigration, MigrationHistory};

async fn adopt<D: ExecuteMigration>(db: &mut D) -> Result<(), D::Error> {
    let history = MigrationHistory::new("my_library_migrations").expect("the name is valid");
    db.mark_applied(&history, "0001_users").await
}
```

## Several databases

SQL for tables differs between databases, so keep one list for each. `Backend::DIALECT` tells you which one you are on.

<Callout type="warning" title="MySQL: one change per migration">
MySQL can't undo schema changes. If a migration with two changes fails at the second, the first stays, and the migration isn't recorded. With one change each, this can't happen.
</Callout>

If your tables depend on settings or plugins, [Unischema](https://joatloa.github.io/unischema/) can write the scripts for you.
