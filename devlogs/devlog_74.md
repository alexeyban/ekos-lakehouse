# Devlog 74 — Equivalence: both profiles, every reference estate (EKOS RFC 0308, P4.21, P4.22)

**Date:** 2026-12-21
**Branch:** main

## Summary

`tools/equivalence` compares, table by table, what the `trino` and the `native` profile built from one source by one
approved plan. Five estates were built twice in one Compose project (Polaris, SeaweedFS and Trino beside Lakekeeper and
RustFS), the native projects made from the Trino ones by `lakehouse switch native`. The runs found five bugs, two in
EKOS's comparison, two in ekos-cdc's readers and one in the native load, and a `cdc run` that still needed Trino.

| Estate | Source | Load modes | Tables (bronze, silver, marts) | Equal | Planted change found |
|---|---|---|---|---|---|
| Pagila | PostgreSQL 18 | 14 full, 2 incremental, 1 history | 33 | 33, and 33 after changes, a new column and deletes | 33 of 33 |
| LedgerSMB | PostgreSQL 18 | 167 full, 1 history | 335 | 334 + 1 accepted; 335 after changes | 118 of 118 |
| iDempiere | PostgreSQL 18 | 900 full | 1,801 | 1,800 + 1 accepted | 932 of 932 |
| iDempiere | PostgreSQL 18 | 739 incremental by the application's `updated`, 161 full | 1,801 | 1,801; after updates, inserts and a delete, the 9 tables they touch | 933 of 933 |
| iDempiere | Oracle XE 21 | 901 full; 4 marts | 1,807 | 1,806 + 1 accepted | 940 of 940 |
| Dolibarr | MySQL 8.4, ekos-cdc | 431 streamed, 9 full; 3 marts | 883 | 883, and 883 after streamed changes | 498 of 498, then 501 |

The one accepted table each time is a history whose source table has no column that says when a row changed
(`strategy: check`): its versions start when the run saw them. Each native project's health equals its Trino project's
table for table, with 0 unverified: every table's reconciliation with its source found its planted change. The same
tests fail on both, on orphan rows the sources hold (Oracle 15, Dolibarr 1).

Job times, one run each on a machine loaded by the other builds (a direction; P4.23 measures):

| Estate | trino profile | native profile |
|---|---|---|
| Pagila | 1 min 26 s | 18 s |
| LedgerSMB | 7 min 15 s | 56 s |
| Dolibarr | 39 min 38 s | 3 min 17 s |
| iDempiere, PostgreSQL, incremental | 3 h 45 min | 10 min 30 s |
| iDempiere, Oracle | 5 h 17 min | 8 min 14 s |

## The harness

For each table of the schemas named: the definition as Trino reads both (`SHOW CREATE TABLE` without the location:
columns, order, types, NOT NULL, partitioning); V1–V3 of EKOS RFC 0156 with each engine on its own build, then crossed;
every column row by row in Trino (`EXCEPT ALL` both ways, also lists and floats); a planted change V3 has to find. Marts:
DuckDB against Trino, or DuckDB against DuckDB. `accepted-differences.toml` lists what differs by nature (load times, run
ids, the source's log position) with a reason and a `reviewer` that no program fills in; an entry that matches nothing
fails the run.

## Found and fixed

| Where | What | Fix |
|---|---|---|
| EKOS `migrate-validate` | PostgreSQL's `to_char(…, 'YYYY')` writes 1 BC as 0001, like AD 1; Trino writes 0000. iDempiere has 17 tables with such rows: reconciliation failed them on the Trino profile, and could not have told a lost era | the year by ISO 8601 for dates before AD 1 |
| EKOS `migrate-validate` | `GROUP BY bucket` takes a table's own column `bucket` before the alias in PostgreSQL (`c_1099box`) | `GROUP BY 1` |
| ekos-cdc, PostgreSQL | a `timestamp` or `timestamptz` in 1 BC did not parse (a `date` did): ekos-lake could not load the 17 tables | the same year rule |
| ekos-cdc, MySQL | the spatial types had no reader: Dolibarr's three tables with a `geopoint` could not be loaded, so `switch` refused | a whole-table read takes them as bytes, SRID and WKB, as Trino lands them; a change still leaves them out, as Debezium does |
| ekos-lake load | PostgreSQL's `character(n)` kept its trailing spaces; Trino's cast to varchar drops them, as every cast to text does there | dropped for PostgreSQL's `character(n)`; Oracle's and SQL Server's CHAR keep them as before |
| silver YAML | a code of a value list became a key (`labels`, RFC 0298): iDempiere's `<<` is YAML 1.1's merge key for PyYAML, and dbt could not parse the project. ekos-lake's parser took it | YAML 1.1 words quoted as keys too |
| `lakehouse cdc run` | made its tables through Trino, so a native project with ekos-cdc still needed Trino | `ekos-lake load` makes them, and ekos-cdc gets `lake.toml`'s catalog; `cdc status` reads the progress through ekos-lake |

## Knowledge Captured

- **Equality says nothing without a control that fails.** Every comparison plants one change and must find it.
- Load times, run ids and the source's log position differ by nature. Listing them with a reason, and failing on an entry
  that matches nothing, keeps the list from hiding something later.
- A history table of a source table with no "last updated" column starts versions when the run saw them: those columns
  differ, and nothing else.
- A value outside a column's measured scale makes sync propose a schema change and pause the table, on both profiles: the
  changed rows wait for a person, and the two builds agree in waiting.
- Dolibarr keeps money in `DOUBLE(24,8)`: a mart's sum differs in its last bits with the order of addition. Marts compare
  floating-point columns only with `float-decimals`, and say so.
- The Trino profile runs one Dagster step per table, each a Python process: iDempiere's 900 tables took over two hours on a
  loaded machine, the native job five to ten minutes. Not a measurement (P4.23).
- `cargo update -p <one crate>` moved Oxigraph's `md-5` and `rand` back: Oxigraph's hashing no longer compiled. Change a
  git pin in Cargo.lock by its revision alone.
- Editing a shell script while it runs breaks it: bash reads it as it goes.
- The mass-delete guard (5 %) stops a delete of 1 key in 16 on both profiles alike. The test raised the threshold in
  both projects' configuration; on real data that is the operator's decision.
- Not covered: Oracle and LedgerSMB loaded only in full (their watermarks need a trigger or the application's facts),
  and the second state of the incremental iDempiere estate was built for the 9 assets it touched, not by the whole job.

## Files Changed

| File | Change |
|---|---|
| `tools/equivalence/` | the harness, its README, the default accepted list, the stack's Trino catalogs |
| `crates/lakehouse-ext/src/cdc.rs`, `native.rs`, `switch.rs` | `cdc run`, `status` and preflight on the native profile |
| `crates/lake-client/src/config.rs` | `LakeConfig::cdc_sink` |
| `crates/ekos-lake/src/main.rs` | `tables` prints ekos-cdc's progress |
| `crates/lake-load/src/{lib,source}.rs` | PostgreSQL `character(n)` without trailing spaces |
| `crates/silver/src/lib.rs` | YAML 1.1 keys quoted |
| `Cargo.toml`, `Cargo.lock` | ekos-cdc 93039e5, EKOS 425f1b4 |
| `docs/native-engine.md` | equivalence, ekos-cdc |
