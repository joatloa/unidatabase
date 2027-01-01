---
title: Databases
description: What each database can do, and what to look out for.
icon: database
---

## What exists where

If a database can't do something, the method for it doesn't compile:

| Operation | SQLite | PostgreSQL | MySQL |
|---|:---:|:---:|:---:|
| `RETURNING` | Yes | Yes | No |
| Schemas | No | Yes | Yes |
| `MERGE` | No | Yes | No |
| Types of your own | No | Yes | No |
| Materialized views | No | Yes | No |

`MERGE` needs PostgreSQL 15, and PostgreSQL 17 together with `RETURNING`.

Other clauses are checked when a Uniquery query is compiled, before it is sent. An `ON CONFLICT` on MySQL fails there. SQL that you write by hand isn't checked.

## SQLite

- **Few types.** Decimals, UUIDs, JSON, dates and times are stored as text. Declare decimal columns as `TEXT`, because `DECIMAL` turns them into numbers that can lose digits.
- **Writers wait.** See [database is locked](../guides/transactions.md#good-to-know).
- **Diesel** doesn't report the declared type of a column. Booleans arrive as `0` or `1`, and dates as text. Both still convert into `bool` and the `chrono` types.

## PostgreSQL

- **Strict types.** A value is sent with its own type. For a column of another type, such as an enum, add a cast: `$1::mood`.
- **Arrays** can't be read. Cast them to text in the query: `tags::text`. With Diesel, this also applies to enums.

## MySQL

- **No `RETURNING`.** See [how to get a new ID](../guides/running-queries.md#get-rows-back-from-a-change).
- **Schema changes are final.** Neither a transaction nor a failed migration undoes them.
- **UUIDs** are sent as text. Store them in `CHAR(36)`.
- **`TIMESTAMP`** is read in the time zone of the connection. Keep it at UTC.
- **Spatial types** can't be read. Convert them in the query. With Diesel, they and vector types cause a panic.
