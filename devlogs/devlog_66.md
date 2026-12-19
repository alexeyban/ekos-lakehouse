# Devlog 66 — The native loader: source to bronze without Trino (EKOS RFC 0308 P4.7, P4.9)

**Date:** 2026-12-19
**Branch:** main

## Summary

`ekos-lake load` reads the approved plan (`lakehouse.lock.json`) and loads source tables into bronze: ekos-cdc's
readers, Arrow batches, one Iceberg commit a table. Full loads replace the rows and follow the plan's columns in the
same snapshot; incremental loads evolve the schema, then append from the highest watermark. Not built yet: the
key-set diff and the mass-delete guard (P4.8), and `ekos-lakehouse` calling it (P4.18, P4.19).

| iDempiere on Oracle XE, 849 tables, 183,562 rows | |
|---|---|
| Equal to the bronze Trino loaded: rows (`EXCEPT ALL` both ways), names, types | **849 of 849** |
| First load | 31 s, 8 tables at a time, peak 334 MB |
| Second cycle (134 full, 715 incremental) | 22 s |

Trino took 148 s for its first load with 4 at a time in its 2 GB sandbox. That is not a fair comparison; P4.23 makes one.

## Implementation details worth remembering

- **A read that dies is not the end of a table.** The queue between reader and writer ends with an explicit mark; a
  queue that only closes is an error, so nothing is committed.
- **New columns and new rows are one snapshot** (`Change.schema`). A column keeps its field id when its type is the same
  or a promotion; otherwise it is another column of the same name.
- **The watermark is taken one microsecond early.** A source with seven digits may have been rounded up on its way to
  bronze, and a row between the two would never be read. An Oracle `DATE` compares as a `DATE`.
- `_ekos_loaded_at` never goes back, whatever the machine's clock does: silver takes the latest version of a key by it.

## Knowledge Captured

- **Oracle plans a join over its dictionary afresh for every literal.** One table's primary key took 0.8 s with the name
  in the text and 0.04 s by a bind variable: 411 s → 21 s for 849 tables.
- The connectors needed librdkafka only through the pipeline's crate. It is now a feature there, so `ekos-lake` builds
  without it.
- Two planted defects (a dead reader taken for the end, the schema left out of the commit) were each caught.

## Open

- Tried on Oracle only. PostgreSQL, SQL Server, MySQL and MariaDB are read by the same code and tested in ekos-cdc, but
  no plan of theirs was loaded (P4.21, P4.22).
