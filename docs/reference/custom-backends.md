---
title: Custom backends
description: Connect a driver that Unidatabase doesn't know.
icon: puzzle
---

Most people never need this page. It is for connecting another driver, or for a fake database in tests.

Implement two traits for your executor:

| Trait | You provide |
|---|---|
| `Context` | `Target`, the kind of database, `Error`, and `ADAPTER` |
| `Driver` | `fetch`, which returns rows, and `run`, which returns the number of changed rows |

You then get `ExecuteSearch`, `ExecuteInsert` and every other statement that the target supports.

- Your error type has to implement `DatabaseError`, and convert from `CompileError` and `DecodeError`. If you have none, use `unidatabase::Error`.
- For pools, transactions and migrations, implement `Poolable`, `Transactionable` and `ExecuteMigration` as well.

The [API reference](https://docs.rs/unidatabase) describes each method. The adapters in [`src/adapter`](https://github.com/joatloa/unidatabase/tree/main/crates/unidatabase/src/adapter) are complete examples.
