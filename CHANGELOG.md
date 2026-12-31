# Changelog

## 0.2.0

The interface was redesigned, so code for 0.1 has to be rewritten. The [README](README.md) shows the new API.

### Changed

- **Operations have two sides.** Queries implement `Searchable`, `Insertable` and so on, and run with `query.execute(&mut db)`. Databases implement the matching `ExecuteSearch`, `ExecuteInsert` and so on. An adapter only needs `Driver`.
- **No adapter is enabled by default.** Choose one, such as `sqlx-sqlite`. Uniquery is an optional feature, which is on by default.
- `DatabaseValue` is now `Value`, with more types, and rows are always a `DynamicRow`.
- Errors implement `DatabaseError`, which tells the kind of error and the violated constraint.
- Transactions accept async closures and any error type, and roll back on every `Err`. A failed rollback is reported.
- SQLite transactions take the write lock when they start. Two that read and then write no longer fail with `database is locked`. Use `TransactionOptions::read_only` to avoid the lock.
- Migrations are created with `Migration::new`, and `Migrator::new` returns a `MigrationError`.
- `RETURNING` is checked at compile time: MySQL has no `execute_returning`. Uniquery rejects other clauses that the database does not have, before the query is sent.
- Public enums and `Migration` are `#[non_exhaustive]`.
- **Rust 1.100 and Uniquery 0.3 or newer are required.**

### Removed

- `last_insert_id`. Use `RETURNING`, or create the ID in the application.

### Added

- `#[derive(FromRow)]` behind the `derive` feature, with `rename`, `default`, `skip`, `flatten` and `try_from`.
- `FromValue` for all common numbers, `chrono` and `uuid` types, and JSON.
- `execute_one` and `execute_optional`, for queries with exactly or at most one row.
- `&Pool` runs queries, so that shared pools need no clone.
- Migrations take a lock, so that several instances can start at once. Applied migrations are compared with their checksum, and `MigrationHistory` gives each library its own table.
- `execute_search_stream` and `execute_stream`, which return the rows one by one, for large results.
