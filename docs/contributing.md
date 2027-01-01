---
title: Contributing
description: Run the tests and benchmarks.
icon: git-pull-request
---

## Tests

SQLite tests need no server:

```sh
cargo test-sqlite
```

For PostgreSQL and MySQL, start the containers and set the server URLs:

```sh
docker compose up -d --wait

export SQLX_POSTGRES_URL=postgres://postgres:1234@127.0.0.1:15432/unidatabase_test
export DIESEL_POSTGRES_URL=$SQLX_POSTGRES_URL
export SQLX_MYSQL_URL=mysql://root:1234@127.0.0.1:13306/unidatabase_test
export DIESEL_MYSQL_URL=$SQLX_MYSQL_URL

cargo test-all
```

Without these variables, server tests are skipped locally and fail in CI.

## Benchmarks

```sh
cargo bench --all-features --bench uniquery  # compilation and row decoding
cargo bench --all-features --bench sqlx      # adapter against native SQLx
cargo bench --all-features --bench diesel    # adapter against native Diesel
```

## Documentation

These pages are in the `docs` folder. `cargo test --doc --all-features` compiles their examples, and `npm ci` followed by `npm run dev` shows the website while you write.
