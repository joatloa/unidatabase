# Unidatabase

**Write a Rust library once, and let it run on the database and driver that its users choose.**

**[Read the documentation](https://joatloa.github.io/unidatabase/)**

Unidatabase is for library authors. If you are writing an application, use SQLx or Diesel directly.

## Features

- **Six adapters:** SQLx and Diesel Async, each for SQLite, PostgreSQL and MySQL.
- **Your SQL or a query builder:** run SQL with bound parameters, or queries built with [Uniquery](https://github.com/joatloa/uniquery).
- **Rows as your types:** tuples, structs with `#[derive(FromRow)]`, or a stream for large results.
- **Transactions:** every error rolls back, including your own. Nested ones become savepoints.
- **Migrations:** run once, even if several servers start at the same time.
- **Errors without a driver:** find out which constraint was violated.
- **Checked at compile time:** `RETURNING` on MySQL does not compile.

## Example

This function works with every adapter:

```rust
use unidatabase::{ExecuteSearch, SqlTarget};

async fn all_users<D>(db: &mut D) -> Result<Vec<(i64, String)>, D::Error>
where
    D: ExecuteSearch,
    D::Target: SqlTarget,
{
    db.execute_search("SELECT id, name FROM users").await
}
```

The library needs no adapter. The application enables the one for its database:

```toml
unidatabase = { version = "=0.2.0", features = ["sqlx-sqlite"] }
```

Any release can contain breaking changes, so pin an exact version. Rust 1.100 or newer is required.

## License

[MIT](LICENSE)
