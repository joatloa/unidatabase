---
title: Installation
description: What to add to Cargo.toml, for a library and for an application.
icon: download
---

You need Rust 1.100 or newer.

## In a library

Don't switch on a database. Your library only needs the traits and types, and the application chooses the rest:

```toml title="Cargo.toml"
[dependencies]
unidatabase = "=0.2.0"
uniquery = "0.3" # Only if you build queries with Uniquery
```

[Uniquery](https://joatloa.github.io/uniquery/) support is on by default. If you only write SQL by hand, turn it off with `default-features = false`.

To test your library, add a real database for the tests only:

```toml title="Cargo.toml"
[dev-dependencies]
unidatabase = { version = "=0.2.0", features = ["sqlx-sqlite"] }
sqlx = { version = "0.8", features = ["runtime-tokio", "sqlite"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

## In an application

Switch on the adapter for your driver and database. You also need the driver itself, because you create the connection with it:

<Tabs>
  <Tab title="SQLx">

  ```toml
  [dependencies]
  unidatabase = { version = "=0.2.0", features = ["sqlx-postgres"] }
  sqlx = { version = "0.8", features = ["runtime-tokio", "postgres"] }
  ```

  </Tab>
  <Tab title="Diesel Async">

  ```toml
  [dependencies]
  unidatabase = { version = "=0.2.0", features = ["diesel-postgres"] }
  diesel-async = { version = "0.10", features = ["postgres", "deadpool"] }
  ```

  </Tab>
</Tabs>

Replace `postgres` with `sqlite` or `mysql` for another database. [Features](../reference/features.md) lists them all.

## One version for everybody

The library and the application must use the **same version** of Unidatabase. Otherwise Rust sees two different sets of traits, and reports that a trait is not implemented although it seems to be.

If your library's public API uses these traits, re-export the crate, so that users can't get a different version by accident:

```rust
pub use unidatabase;
```
