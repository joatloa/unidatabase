---
title: Performance
description: What the extra layer costs, compared with using the driver directly.
icon: gauge
---

For most queries, the database takes far longer than Unidatabase does. You notice it mainly when you read thousands of small rows at once.

These results come from benchmarks run on GitHub Actions. Each cell shows the median as `native → Unidatabase`, with the difference relative to native. A negative difference means Unidatabase measured faster. Shared CI runners are noisy, so small differences should be treated as indicative only.

The clearest overhead appears in large narrow-row fetches, particularly with Diesel on PostgreSQL. Large wide-row fetches show a different pattern: Unidatabase is substantially faster in some cases, notably Diesel on MySQL and SQLx on SQLite. The benchmarks alone don't establish why these differences occur.

## SQLx

| Operation | SQLite | PostgreSQL | MySQL |
|---|---:|---:|---:|
| Fetch 1 narrow row | 21.8 µs → 24.0 µs (+10%) | 144 µs → 145 µs (+1%) | 215 µs → 216 µs (+0%) |
| Fetch 100 narrow rows | 121 µs → 142 µs (+17%) | 225 µs → 244 µs (+9%) | 292 µs → 316 µs (+8%) |
| Fetch 10,000 narrow rows | 9.97 ms → 10.6 ms (+7%) | 6.14 ms → 7.52 ms (+22%) | 5.94 ms → 7.34 ms (+23%) |
| Fetch 1 wide row | 25.8 µs → 28.0 µs (+9%) | 150 µs → 157 µs (+5%) | 183 µs → 194 µs (+6%) |
| Fetch 100 wide rows | 630 µs → 618 µs (-2%) | 504 µs → 543 µs (+8%) | 475 µs → 513 µs (+8%) |
| Fetch 10,000 wide rows | 104 ms → 71.7 ms (-31%) | 35.0 ms → 39.5 ms (+13%) | 23.2 ms → 28.3 ms (+22%) |
| Lookup, 1 parameter | 21.8 µs → 22.8 µs (+5%) | 147 µs → 148 µs (+1%) | 176 µs → 179 µs (+2%) |
| Lookup, 50 parameters | 29.7 µs → 30.4 µs (+2%) | 165 µs → 167 µs (+1%) | 208 µs → 211 µs (+2%) |
| Insert, 5 parameters | 24.6 µs → 24.5 µs (-1%) | 157 µs → 157 µs (0%) | 168 µs → 171 µs (+2%) |
| Insert, 50 parameters | 27.0 µs → 28.0 µs (+4%) | 162 µs → 161 µs (0%) | 183 µs → 183 µs (0%) |
| Transaction, 10 inserts | 265 µs → 314 µs (+18%) | 1.72 ms → 1.74 ms (+1%) | 1.94 ms → 1.97 ms (+2%) |
| Pool acquire and query | 94.8 µs → 94.9 µs (0%) | 402 µs → 408 µs (+1%) | 454 µs → 466 µs (+3%) |

## Diesel Async

| Operation | SQLite | PostgreSQL | MySQL |
|---|---:|---:|---:|
| Fetch 1 narrow row | 31.6 µs → 33.3 µs (+6%) | 280 µs → 283 µs (+1%) | 226 µs → 230 µs (+1%) |
| Fetch 100 narrow rows | 97.3 µs → 117 µs (+20%) | 317 µs → 347 µs (+10%) | 302 µs → 303 µs (0%) |
| Fetch 10,000 narrow rows | 6.29 ms → 7.85 ms (+25%) | 3.32 ms → 5.14 ms (+55%) | 6.03 ms → 6.84 ms (+13%) |
| Fetch 1 wide row | 42.7 µs → 43.1 µs (+1%) | 300 µs → 303 µs (+1%) | 220 µs → 220 µs (0%) |
| Fetch 100 wide rows | 501 µs → 507 µs (+1%) | 470 µs → 462 µs (-2%) | 643 µs → 498 µs (-23%) |
| Fetch 10,000 wide rows | 52.6 ms → 53.7 ms (+2%) | 18.1 ms → 18.4 ms (+2%) | 36.8 ms → 23.0 ms (-37%) |
| Lookup, 1 parameter | 31.6 µs → 32.5 µs (+3%) | 266 µs → 279 µs (+5%) | 199 µs → 204 µs (+2%) |
| Lookup, 50 parameters | 44.5 µs → 46.8 µs (+5%) | 328 µs → 338 µs (+3%) | 252 µs → 256 µs (+2%) |
| Insert, 5 parameters | 33.7 µs → 34.1 µs (+1%) | 300 µs → 307 µs (+2%) | 205 µs → 208 µs (+1%) |
| Insert, 50 parameters | 43.2 µs → 45.5 µs (+5%) | 344 µs → 354 µs (+3%) | 258 µs → 257 µs (0%) |
| Transaction, 10 inserts | 347 µs → 386 µs (+11%) | 3.23 ms → 3.16 ms (-2%) | 2.24 ms → 2.25 ms (0%) |
| Pool acquire and query | 61.3 µs → 62.9 µs (+3%) | 384 µs → 377 µs (-2%) | 285 µs → 289 µs (+2%) |

## Query compilation

| Query | Uniquery alone | Through Unidatabase |
|---|---:|---:|
| Primary key select | 560 ns | 705 ns |
| Select with joins | 2.81 µs | 3.04 µs |
| Insert of 100 rows | 21.4 µs | 27.3 µs |

## Row decoding

Time to decode 10,000 rows, with no database involved:

| Rows | By hand | Into a tuple | By column name |
|---|---:|---:|---:|
| Narrow | 186 µs | 300 µs | 514 µs |
| Wide | 71.9 µs | - | 8.22 ms |

Looking columns up by name is much slower than the by-hand baseline on wide rows. In hot paths, consider reading values by position.
