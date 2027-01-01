---
title: Portable code
description: Write functions that work with every driver, and with every database that you want to support.
icon: globe
---

## Ask only for what you need

A function lists what its database has to be able to do. Anything that can do it is accepted:

```rust
use unidatabase::{ExecuteSearch, ExecuteUpdate, SqlTarget};

async fn deactivate_all<D>(db: &mut D) -> Result<i64, D::Error>
where
    D: ExecuteSearch + ExecuteUpdate,
    D::Target: SqlTarget,
{
    db.execute_update("UPDATE users SET active = FALSE").await?;
    let (count,) = db.execute_search_one("SELECT COUNT(*) FROM users").await?;
    Ok(count)
}
```

Two lines do the work:

- `D: ExecuteSearch + ExecuteUpdate` is what the function does.
- `D::Target: SqlTarget` means "any database that understands SQL". Write `Target = Postgres` instead to accept only one.

## Differences between databases

The driver is hidden, but the SQL still has to suit the database. There are three ways to deal with that.

**Build queries with Uniquery.** It writes the placeholders and quotes that each database wants, and refuses clauses that it doesn't have. For most libraries, this is the easiest way.

**Write your own query type.** It can look at the database and choose the SQL:

```rust
use unidatabase::{CompileError, Dialect, Searchable, SqlTarget, Statement, params};

struct UserById(i64);

impl<T: SqlTarget> Searchable<T> for UserById {
    fn into_compiled(self) -> Result<Statement, CompileError> {
        let placeholder = match T::DIALECT {
            Dialect::Postgres => "$1",
            _ => "?",
        };
        let sql = format!("SELECT name FROM users WHERE id = {placeholder}");
        Ok(Statement::new(sql, params![self.0]))
    }
}
```

Run it like any other query, with `UserById(1).execute(&mut db)`.

**Keep to SQL that all of them share.** This works for simple statements without parameters, as in the first example.

<Callout type="warning" title="Test every database that you support">
Code that compiles can still contain SQL that one database rejects. Run your tests against each of them.
</Callout>

## Help your users

- Don't switch on an adapter in your library. [Installation](../getting-started/installation.md) explains why.
- Keep your library's migrations in [a table of their own](./migrations.md#give-your-library-its-own-table).
- Say in your docs which databases you have tested.
