# Devlog 69 — Silver, history, maintenance and Flight SQL on the native engine (EKOS RFC 0308, 0310, 0311)

**Date:** 2026-12-20
**Branch:** main

## Summary

P4.10–P4.13 and P4.15: `ekos-lake build`, `translate` and `maintain`, and Arrow Flight SQL beside the PostgreSQL protocol.
The runner reads the dbt project as it is on disk and leaves what dbt-trino leaves, which is recorded and required.

| Check | Result |
|---|---|
| A project of every shape over five steps against dbt-trino 1.11: every row, every test's answer, ids and edges | equal |
| iDempiere, translated whole (869 files): silver, gold against dbt-trino's, compared in Trino | 849 of 849, 4 of 4 |
| Its manifest against dbt's: 16,726 nodes | the same ids and edges |
| Its build: 849 models, 4 marts, 15,873 tests | 39 s, peak 738 MB |
| Merge and history tables read by Trino, before and after `maintain` | the same rows |
| Planted defects | 16 of 16 caught |

dbt-trino built the 853 tables alone in 97 s on the 2 GB sandbox. That is not a fair comparison; P4.23 makes one.

## Decisions

- **One primitive for every change of rows** (`rewrite.rs`): a query that gives rows with the file and place of the version
  they replace, or with none. Merge, history and deletes are queries over it.
- **A translator for any project, not a second set of templates** (`lake-sql::project`). What has no rule is left out and
  named. The profile says whose SQL a project is, and the runner refuses another's.
- **`arrow-flight`, not `datafusion-flight-sql-server`:** that one has no limits, does not answer what drivers ask first, and
  takes Substrait plans past any check of the SQL.

## Knowledge Captured

- **sqlparser 0.62 reads `a IS DISTINCT FROM b AND c` as `a IS DISTINCT FROM (b AND c)`.** With booleans there is no error.
  Every query of the engine and the endpoint goes through `parse.rs` now.
- **dbt-trino shifts history's times outside UTC.** Its client sends the machine's zone and the times go through a zoned
  column: in Warsaw they came back an hour earlier, and a version was closed again on every run. Containers run in UTC.
- dbt-trino's default incremental strategy is to append, also with a `unique_key`.
- dbt skips a model when a test of its *source* fails, and not other tests of that model.
- A session copied from another shares its list of catalogs: a table registered for one query was visible to the next.
- `serde_json` keeps or sorts keys depending on who else is built: a test must not count on either.
- ADBC's Go driver sends base64 without padding; the JDBC driver sends `?`.
- A finding in iDempiere's demo data: `M_INOUT.POSTED` holds a value that is neither `Y` nor `N`, so the flag's test fails and
  the model is skipped, by dbt too.
- The lineage check compared upper-case names with lower-case ones: 0 of 17,769 on an Oracle project. It is 15,543 now.

## Open

- **The Pentaho and Talend verification runs on this engine** (RFC 0310 §5). The dialect has rules for 8,077 of their 11,772
  queries, so it is not their runner yet.
- Dagster (P4.18), and one switch for the whole profile (P4.19).
- A merge's rows are kept in memory to 64 MB and then in a file; a large one was not measured.
