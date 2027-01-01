---
title: Transactions
description: Make several statements succeed or fail together.
icon: shield-check
---

A transaction is a group of statements that count as one. If something fails halfway, the database looks as if nothing happened.

<Diagram title="Ok keeps everything, and Err undoes everything">

```mermaid
flowchart LR
  begin["Begin"] --> callback["<b>Your callback</b><br/>runs its statements"]:::yours
  callback -->|Ok| commit["<b>Commit</b><br/>everything is kept"]
  callback -->|Err| rollback["<b>Roll back</b><br/>nothing is kept"]
```

</Diagram>

```rust
use unidatabase::{ExecuteSql, SqlTarget, Transactionable};

async fn transfer<D>(db: &mut D) -> Result<(), D::Error>
where
    D: Transactionable,
    D::Target: SqlTarget,
    D::Transaction: ExecuteSql,
{
    db.transaction(async |tx| {
        tx.execute_sql("UPDATE accounts SET balance = balance - 10 WHERE id = 1").await?;
        tx.execute_sql("UPDATE accounts SET balance = balance + 10 WHERE id = 2").await?;
        Ok(())
    })
    .await
}
```

Run everything on `tx`, not on `db`. Note that the bounds are on `D::Transaction`, because that is what runs the statements.

Use `async move |tx|` if the callback needs values of the function around it.

## Stop with your own error

The callback can return any error that the database's error converts into. Every `Err` undoes the transaction:

```rust
use unidatabase::{ExecuteUpdate, SqlTarget, Transactionable};

enum WithdrawError<E> {
    NotEnoughMoney,
    Database(E),
}

impl<E> From<E> for WithdrawError<E> {
    fn from(error: E) -> Self {
        Self::Database(error)
    }
}

async fn withdraw<D>(db: &mut D) -> Result<(), WithdrawError<D::Error>>
where
    D: Transactionable,
    D::Target: SqlTarget,
    D::Transaction: ExecuteUpdate,
{
    db.transaction(async |tx| {
        let sql = "UPDATE accounts SET balance = balance - 10 WHERE balance >= 10";
        if tx.execute_update(sql).await?.rows_affected == 0 {
            return Err(WithdrawError::NotEnoughMoney);
        }
        Ok(())
    })
    .await
}
```

## A transaction inside another

Starting one on `tx` creates a **savepoint**. If the inner one fails, only its own changes are undone, and you decide whether the outer one goes on.

## Only reading

Say so with an option:

```rust
use unidatabase::{ExecuteSearch, SqlTarget, TransactionOptions, Transactionable};

async fn report<D>(db: &mut D) -> Result<i64, D::Error>
where
    D: Transactionable,
    D::Target: SqlTarget,
    D::Transaction: ExecuteSearch,
{
    db.transaction_with(TransactionOptions::new().read_only(), async |tx| {
        let (count,) = tx.execute_search_one("SELECT COUNT(*) FROM users").await?;
        Ok(count)
    })
    .await
}
```

PostgreSQL and MySQL then reject changes. SQLite doesn't, but the transaction no longer has to wait for others that write.

## Good to know

<Accordion>
  <AccordionItem title="SQLite: database is locked">

  Only one connection can write to SQLite at a time. A transaction takes the write lock when it begins, and others wait for it.

  How long they wait is the busy timeout. SQLx sets it to 5 seconds. **In Diesel it is zero**, so they fail at once. Run `PRAGMA busy_timeout = 5000` on every connection there.

  </AccordionItem>
  <AccordionItem title="MySQL: changes to tables can't be undone">

  MySQL saves every schema change, such as `CREATE TABLE`, immediately. A transaction can't undo it, nor what came before it.

  </AccordionItem>
  <AccordionItem title="What if the rollback fails?">

  You get that error instead of the one from your callback.

  </AccordionItem>
</Accordion>
