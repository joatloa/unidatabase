---
title: Cargo features
description: Everything that you can switch on.
icon: toggle-right
---

No adapter is on by default.

## Adapters

| Database | SQLx | Diesel Async |
|---|---|---|
| SQLite | `sqlx-sqlite` | `diesel-sqlite` |
| PostgreSQL | `sqlx-postgres` | `diesel-postgres` |
| MySQL | `sqlx-mysql` | `diesel-mysql` |

`sqlx-all` and `diesel-all` switch on all three databases of a driver, and `full` all six.

These become executors:

| Driver | Types |
|---|---|
| SQLx | The pool, a pooled connection, a connection, a transaction |
| Diesel Async | A `deadpool` pool, a pooled connection, a connection |

## Everything else

| Feature | Adds |
|---|---|
| `uniquery-types` (default) | `uniquery`, and its decimal, UUID, JSON, date and time values |
| `uniquery` | Queries built with Uniquery |
| `derive` | `#[derive(FromRow)]` |
| `chrono` | Reading dates and times |
| `uuid` | Reading UUIDs |
| `json` | Reading `serde_json::Value` |
