# Devlog 75 — Measurements: both profiles on one host; release 0.2.0 (EKOS RFC 0308, P4.23)

**Date:** 2026-12-21
**Branch:** main

## Summary

The `trino` and the `native` profile measured on one machine (AMD Ryzen 5 5600H, 12 threads, 62 GB; Linux 6.8; a
desktop with a browser open, load about 1 at rest), on the estates of devlog 74. Each profile ran with the other's
services stopped; the source databases count toward neither. Memory is the sum over the profile's containers and the
command's own processes, sampled every half second (`tools/measure`). The same day, at the owner's request, release 0.2.0
was published.

## Results

| Run (one run each) | trino: time | peak memory | CPU | native: time | peak memory | CPU |
|---|---|---|---|---|---|---|
| Idle, with Dagster | — | 3.6 GB | 17 s | — | 0.8 GB | 39 s |
| 5,000,000 rows: load, compare, silver (2nd run) | 1 min 44 s | 4.0 GB | 146 s | 59 s | 1.0 GB | 52 s |
| iDempiere, first full build | 2 h 53 min | 6.8 GB | 38718 s | 7 min 34 s | 3.8 GB | 1136 s |
| iDempiere, incremental cycle | 3 h 13 min | 6.9 GB | 43325 s | 7 min 13 s | 3.7 GB | 1072 s |
| Dolibarr with ekos-cdc: snapshot and build (no marts, see below) | 24 min 59 s | 5.2 GB | 5529 s | 2 min 45 s | 1.8 GB | 293 s |
| iDempiere, maintenance | 3 min 11 s | 3.9 GB | 381 s | 19 s | 0.6 GB | 51 s |

What the profiles hold: the trino profile is Trino (its container limit, 2 GB, which it reached in every build), Polaris
(its catalog in memory, 6,030 tables registered), SeaweedFS and Dagster with dbt-trino; the native profile is Lakekeeper
and its PostgreSQL, RustFS and Dagster, which runs `ekos-lake`. A deployed Polaris keeps its catalog in a database too,
which the trino figures leave out. At rest, Dagster serving the iDempiere project took 1.9 GB with dbt-trino's
definitions and 0.7 GB with the native ones.

**Where the time goes on the trino profile:** one Dagster step per table, each a Python process that loads the
definitions and calls Trino. iDempiere's 900 tables took 10.8 CPU-hours for a build whose work Trino does in a fraction of
it. An incremental cycle costs as much as a first build on both profiles: 161 tables load in full, silver is replaced.

| Cold start (median of three) | trino | native |
|---|---|---|
| services started to `SELECT 1` | 13.0 s | 0.8 s (`ekos-lake query`) |
| to a first table scan | 18.5 s | 1.0 s |
| `ekos-lake serve` started to its first answer | | 0.05 s |

Polaris stayed up for the trino profile's cold start: the sandbox's Polaris forgets its tables when it stops.

**Load throughput:** 5,000,000 rows (six columns, 590 MB in PostgreSQL) loaded, compared with the source and built into
silver: 104 s on the trino profile, 59 s on the native one, about 85,000 rows a second.

**Query latency** through each profile's SQL door, the Trino HTTP API and `ekos-lake serve` (PostgreSQL protocol),
median of five after one to warm; the same rows on both:

| Query | rows | trino | native |
|---|---|---|---|
| orders by month | 4 | 90 ms | 68 ms |
| top customers | 6 | 125 ms | 114 ms |
| columns per table | 20 | 95 ms | 74 ms |
| distinct values | 1 | 70 ms | 61 ms |
| tables and their columns | 20 | 168 ms | 138 ms |
| a window | 100 | 89 ms | 78 ms |
| one row by key | 1 | 82 ms | 60 ms |
| 5,000,000 rows: by day | 100 | 514 ms | 411 ms |
| 5,000,000 rows: top groups | 10 | 248 ms | 328 ms |
| 5,000,000 rows: a filter on text | 1 | 633 ms | 704 ms |
| 5,000,000 rows: distinct | 1 | 138 ms | 287 ms |
| 5,000,000 rows: one row by key | 1 | 245 ms | 132 ms |
| 5,000,000 rows: a join | 5 | 232 ms | 546 ms |

On the small tables the native endpoint answers sooner; on 5,000,000 rows Trino is faster at a distinct count, a join and
grouping (up to 2.4 times), the native engine at a lookup by key.

**TPC-H, scale factor 1**, as a check of the engines' setup and not a result: Trino's generator, prices cast to
`decimal(15,2)` as the specification has them, written by Trino; both engines read the same files. All 22 queries return
the same rows on both.

| Query | rows | Trino | native |
|---|---|---|---|
| Q1 | 4 | 568 ms | 482 ms |
| Q2 | 100 | 668 ms | 284 ms |
| Q3 | 10 | 974 ms | 486 ms |
| Q4 | 5 | 462 ms | 285 ms |
| Q5 | 5 | 895 ms | 755 ms |
| Q6 | 1 | 203 ms | 406 ms |
| Q7 | 4 | 909 ms | 638 ms |
| Q8 | 2 | 1024 ms | 837 ms |
| Q9 | 175 | 1528 ms | 1068 ms |
| Q10 | 20 | 772 ms | 540 ms |
| Q11 | 1048 | 278 ms | 224 ms |
| Q12 | 2 | 344 ms | 623 ms |
| Q13 | 42 | 915 ms | 246 ms |
| Q14 | 1 | 578 ms | 417 ms |
| Q15 | 1 | 406 ms | 645 ms |
| Q16 | 18314 | 396 ms | 147 ms |
| Q17 | 1 | 610 ms | 1040 ms |
| Q18 | 57 | 929 ms | 1119 ms |
| Q19 | 1 | 986 ms | 633 ms |
| Q20 | 186 | 453 ms | 558 ms |
| Q21 | 100 | 1193 ms | 1036 ms |
| Q22 | 7 | 216 ms | 156 ms |
| **sum** | | **15.3 s** | **12.6 s** |

**Disk.** iDempiere after maintenance, the data files of the tables' current snapshots: bronze 9.2 MB in 466 files on
the trino profile, 16.3 MB in 824 files on the native one; silver 8.9 and 12.3 MB. Both write Parquet with ZSTD;
parquet-rs's files are about 14 % larger for the same rows (`ad_column`: 1.44 against 1.25 MB), and the native
maintenance leaves more small files in tables that only grew a little. Images: Trino 1.38 GB, Polaris 739 MB, SeaweedFS
529 MB; Lakekeeper 228 MB, its PostgreSQL 294 MB, RustFS 811 MB; Dagster with dbt 959 MB on both; the native profile's
single image 1.65 GB.

## Release 0.2.0

The owner asked for the repository to be published with the recent version. `v0.2.0` on GitHub: the full package for
Linux x86_64 (`ekos-lakehouse`, `ekos-lake`, Python, the console), the two programs as static binaries, `SHA256SUMS` and
`install.sh`, built against EKOS `425f1b4`. Checked before publishing: the installer from the local files, both
programs' versions, the static ones in an empty Alpine; after, the download's checksum. The native image is not on a
registry yet.

## Knowledge Captured

- **The sandbox's Polaris forgets every table when its container stops**, not only when it is made again. A script that
  switches profiles must never stop it; `catalog-register.py` (ekos-lakehouse-dolibarr) registers 6,030 tables again
  from storage in about ten minutes, and missed one silver table whose newest metadata was in a dbt temporary directory.
- Trino's `tpch` connector types prices as `double`; Q15 compares two sums of them, which a parallel engine adds in
  different orders: no row on the native engine. With decimals both agree.
- Copying a project under a new namespace prefix leaves its approved marts naming the old silver schema: the Dolibarr
  copies built no marts here (the times above are without them). `generate` does not rewrite an approved mart.
- `bc` writes `.77`, which is not JSON.
- The tool that ran these checks answered an identical command from its cache: a polling loop must vary its text.

## Files Changed

| File | Change |
|---|---|
| `tools/measure/` | `sample.py`, `latency.py`, `dashboard.sql`, `tpch.sql`, README |
| `tools/equivalence/stack/catalog/{measure,tpch}.properties` | the 5,000,000-row source and TPC-H data |
| `Cargo.toml`, `Cargo.lock` | 0.2.0 |
