# Devlog 44 — MySQL sandbox, tables from the ETL itself, and the CCAFS pilot pack (EKOS RFC 0288 Part B, S12)

**Date:** 2026-12-09
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

The third pilot, CCAFS `cgiar_result_dashboard`, is Pentaho on MySQL with 214 transformations. It ships its
ETL and nothing else: no schema, no data, no configuration. Verifying it took five pieces:
- a MySQL sandbox for Pentaho;
- tables generated from the ETL itself (`gen-inputs --create`);
- a reader for the SQL of joined queries and for the Kettle steps;
- types the legacy database gives a column, handed to the translation;
- `migrate run --sandbox`, so the workflow starts the runner itself.

All 194 transformations of its eleven cubes ran. 129 ran to their end, 22 tables compare equal, and 18 differ.
17 of the 18 are one translator defect that this run found. The pack is in `docs/demos/ccafs-cgiar/`.

---

## RFC 0288 Part B

### What was built

| Component | File |
|---|---|
| MySQL in the Pentaho sandbox: `mysql:8.4`, settings in the manifest, Connector/J pinned by SHA-256 and mounted into PDI; every database operation per engine; setup SQL per `database`; `data_file` items | `scripts/pentaho-sandbox/run.py` (+ 5 tests) |
| `plan-verify` proposes every connection with its engine | `pentaho_verify.rs::proposed_plan` |
| `gen-inputs --create`: tables in their connection's database, `create.sql` per engine, the plan's `sql`/`load` entries in the report | `pentaho_verify.rs` (`Creation`) |
| Rows from the SQL text of queries the IR's generator cannot trace: shared join domains (union-find over join pairs), filter literals plus one non-matching value, numeric types where compared with numbers | `sql_fixture.rs` (5 tests) |
| Tables from the Kettle steps: Table output without fields (stream followed back through Table input, Select values, lookups), `SELECT *` sources, Dimension lookup/update (key, version, validity dates) | `kettle_tables.rs` (2 tests) |
| `pentaho verify` gives the translation the run's source catalog: each column with the legacy database's type, a `SELECT *` source with every column; a source dump found by table name when the schema is a MySQL database | `pentaho_verify.rs` (`prepare_with`, `apply_catalog`, `read_dump`) |
| MySQL type names in the Trino mapping | `trino_type_of_pg` |
| `migrate run --sandbox <scripts> [--data <dir>]`: `gen-inputs --create` and the runner, then verify | `migrate_cmd.rs` (`start_sandbox`) |
| Worked plan, docs, pack | `scripts/pentaho-sandbox/ccafs.json`, `docs/pentaho-verify.md`, `docs/evidence-pack.md`, `docs/demos/` |

### Results

**CCAFS**
- **Entries:** each cube job's transformations, in the job's hop order. The jobs themselves need a config CSV
  that is not in the repository and end with a Snowflake/S3 migration.
- **Clean exits over five sandbox runs:** 67 → 84 → 128 → 129 of 194. Each run's failures pointed at the next
  fix: unqualified join columns, staging tables with unlisted fields, Dimension lookups, typed columns.
- **What still fails:**
  - 32 call a stored function of MARLO's database (`is_QA_ready`, `is_policy_excluded`, `clean_html_tags`,
    …), whose body is not in the repository;
  - the rest read what those did not write.
- **Verify:** 22 equal, 18 differ, 111 not verified; 22 of 214 transformations proven by execution; control
  passed; mutants 8 of 10 killed.
- **The pack:** byte-identical on rerun; no local path and no secret value.

**Regression check**, every earlier Pentaho verification re-verified:

| Run | Result |
|---|---|
| Kettle samples, probe run | 19 equal, unchanged |
| Kettle samples, targets run | 2 equal, unchanged |
| SICONV | 4 equal / 6 differ, unchanged |
| TPC-DI | 5 equal / 1 differ, unchanged; models built 41 → 62, failures 23 → 2, from the catalog types |

**Smoke package:** two steps on MySQL, from an empty workspace to the pack in one `migrate run --sandbox` after
the plan was filled. The target table is equal (6 rows).

---

## Knowledge Captured

- **A type 1 dimension with a repeated key in one load is a translator defect.** These are Kettle fields marked
  «Update». Kettle processes rows in arrival order and keeps one row per key, the last value winning. The dbt
  snapshot it became versions every repeated key (3 rows against 146). SQL has no arrival order, so this needs
  a decision, not a patch. Found by the CCAFS run; in EKOS's TODO.
- **MySQL `DATETIME` rounds milliseconds.** Kettle writes a dimension's open end as `2199-12-31 23:59:59.999`; a
  plain `DATETIME` stores `2200-01-01`. I first «fixed» the translation to 2200 and SICONV dropped from 4 to 2
  equal tables. Reverted; the sandbox now creates `DATETIME(3)`. Check every translator change against all
  earlier verifications, not just the run that prompted it.
- **Trino does not cast text to numbers; MySQL does.** A generated TEXT column compared with `1` works in MySQL
  and fails to plan in Trino. Created columns take a numeric type when every value they are given is a number.
- **A step-maintained table is not an IR sink.** Dimension lookup/update with `update = Y` writes its table,
  but the IR does not count it as a sink. Without the step reader, generated rows were loaded into a table the
  package itself fills.
- **A Talend or Pentaho project's own database functions are a hard limit.** The sandbox cannot invent
  `is_QA_ready`. The pack says which transformations depend on one.
- **Building inside the running PDI image needs no network.** The runner fetches the JDBC jar on the host and
  mounts it, so the sandbox network stays internal.

---

## Files Changed

| File | Change |
|---|---|
| `scripts/pentaho-sandbox/run.py`, `test_run.py`, `ccafs.json` | MySQL engine, data files, worked plan |
| `crates/lakehouse-ext/src/sql_fixture.rs`, `kettle_tables.rs` | new |
| `crates/lakehouse-ext/src/pentaho_verify.rs` | `--create`, catalog to the translation, MySQL types and dumps, proposed connections |
| `crates/lakehouse-ext/src/talend_cmd.rs` | `columns_read_in` (dialect) |
| `crates/lakehouse-ext/src/migrate_cmd.rs`, `lib.rs` | `--sandbox`, `--data`, `about` skipped in TODO search |
| `docs/pentaho-verify.md`, `docs/evidence-pack.md`, `docs/demos/**` | MySQL, `--create`, `--sandbox`, the CCAFS pack |
