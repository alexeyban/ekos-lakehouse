# Devlog 70 — The native engine in Dagster, and no Trino in a project's run (EKOS RFC 0308, P4.18)

**Date:** 2026-12-20
**Branch:** main

## Summary

`lakehouse load`, `build` and `maintain` are the native engine's steps, and the generated Dagster code calls them. With
them the scheduled job of a native project, schema sync to marts, runs with Trino stopped.

| Check | Result |
|---|---|
| Plans made with and without Trino, one table for each type of PostgreSQL, MySQL, MariaDB, SQL Server and Oracle (341 planned) | the same file, five of five |
| The connector's type by rule against Trino's recorded one, iDempiere on Oracle | 16,920 of 16,920 columns |
| Pagila by both profiles: bronze, silver and history, compared in Trino; again after a new column, a change and a delete | 33 of 33, both times |
| The same with Trino stopped: sync, bronze, silver, 2 marts | green, marts equal to silver |
| iDempiere on Oracle, 901 tables, in Dagster: loaded and compared | 901 of 901, 1 min 26 s |
| Its silver | 901 built; 2 tests fail on 15 orphan rows that Oracle has too |
| One table without its grant | it fails alone, 16 of 17 done, named in `status` |
| A run stopped in the middle | none of its five processes left, the next one passes |

Pagila took 18 s in Dagster and 1 min 54 s by the Trino profile, one run each on a busy machine with unoptimised binaries:
a direction, not a measurement (P4.23).

## Decisions

- **The steps are commands, and the Dagster code only calls them.** The Trino profile's `definitions.py` fills templates,
  keeps the watermark and mirrors functions of the Rust code. Here that is one implementation, tested with no Dagster, and
  cron can run it too. `ekos-lakehouse` decides, compares and records; `ekos-lake` reads and writes the rows.
- **One step for bronze, not one for each table.** Every step starts a process that reads the definitions. A table that
  fails leaves the others done and is the only one to run again. The asset keys are the Trino profile's.
- **The connector's types by rule** (`bronze::exposed`). The type maps read what Trino's connector calls a column. Trino's
  answers to every type of five engines are recorded, and the plan made without it has to be the same file.
- **A run reads its own results only:** `build` gives `ekos-lake` a new directory, and copies the two files to `dbt/target`
  after. An old `run_results.json` after a build that died would have been a green one.

## Knowledge Captured

- **Oracle's client corrupts the heap when threads connect together.** Instant Client 23.26, glibc 2.41 (Debian 13):
  every run of four readers aborted or hung, `malloc(): unsorted double linked list corrupted` in `OCIServerAttach`. The
  same binary passed four of four on glibc 2.39. Connections are made one at a time now, in ekos-cdc and in EKOS's `ora-live`.
- A dying OCI writes `ORA-24550` to standard **output**: a reader of JSON lines must pass over what is not one.
- MariaDB's connector takes `int unsigned zerofill` for a signed one; PostgreSQL's takes `bit(8)` for one bit.
- `format_type` is `timestamp with time zone[]` for an array too: the check for infinity failed the whole plan of a source
  that had one. A uuid, a list or a time in a model had no Iceberg type here; iDempiere has none of them, and Pagila does.
- A table whose columns are all of types that are not compared made a query with no columns. Its rows are counted now, and it
  is `unverified`, not failed with a syntax error.
- With the Trino profile, the run that finds a new source table fails: dbt builds its model before bronze has it. The next
  run passes. The native profile builds only what the run selected.
- **Dagster refuses a step and a job of one name, but only when a server loads the code:** `dagster job execute` ran it.

## Open

- PostgreSQL's `timetz` and `bit` have no comparison that runs, on either engine.
- MySQL's spatial types, and Oracle's `ROWID`, `UROWID` and `XMLTYPE`, have no reader in ekos-cdc.
- `lakehouse cdc run` prepares bronze through Trino; translated Pentaho and Talend packages need the Trino profile.
- `engine = "native"` as one switch, with a dry run (P4.19); the image and the installer (P4.20).
