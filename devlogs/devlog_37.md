# Devlog 37 — `pentaho verify`: Kettle in a Docker sandbox against the translation (EKOS RFC 0282, S6)

**Date:** 2026-12-08
**PRs:** none (direct to `main`); EKOS devlog_380 (RFC 0282)
**Branch:** `main`

---

## Summary

Pentaho translations now have proof by execution. A package's transformations run in PDI inside a
Docker sandbox with no route out. The translated models are built on a throwaway Trino from the
same rows the sandbox database held, and every gold table is compared through the RFC 0281 verifier.
The first runs found **five translation bugs, all fixed**, and three Kettle semantics that are now
recorded questions.

| Package (data) | Equal | Differs | Not verified | Mutants |
|---|---|---|---|---|
| SICONV-Analytics (generated) | 4, the fact among them | 6 dimensions (two questions) | 1 | 12/15 |
| TPC-DI (generated) | 5 | 1 (`dimtime`, a question) | 2 | no site |
| Pentaho samples (own) | 2 of 2 | 0 | 0 | 4/9 |

Talend fixture B: byte-identical report on the shared harness. Corpus-eval: scoreboard identical, `compare` no regression (the fixes change model SQL, not what translates or parses).

---

## What was built

| Piece | Where |
|---|---|
| PDI image from an owner-supplied zip (SHA-256 checked, in the labels and every manifest; never published) | `docker/verify/{pdi.Dockerfile,build.sh}` |
| Runner: staged package with connections pointed at the sandbox (H2 → PostgreSQL too, self-closing tags, the `PORT_NUMBER` attribute), internal network, PostgreSQL 16, setup SQL (a file, a zip member, a job's SQL entry, a file beside the plan), `drop_constraints`, row-by-row source loading with casts, sources dumped before the run, every table after, hardened PDI container per entry, per-transformation exit from Kettle's log, `--catalog` | `scripts/pentaho-sandbox/run.py`, `test_run.py` |
| Plans | `scripts/pentaho-sandbox/{siconv,tpcdi,samples}.json`, `samples-setup.sql` |
| The harness shared with Talend (`Node`, `Target`, `Lander`; land, build in ref order, compare, control, mutants, run 2) | `lakehouse-ext/src/verify_run.rs` (moved from `talend_cmd.rs`) |
| `pentaho verify` / `gen-inputs` / `plan-verify` | `lakehouse-ext/src/pentaho_verify.rs` |
| Synthetic plans and Pentaho's first pass, shared with corpus-eval | `etl-dbt/src/synth.rs` (moved), `pentaho-dbt::source_reads` |
| Kettle step metrics → path coverage | `etl-verify/src/coverage.rs` |
| `write_pg_csv`; the generator unions columns over every query of a table and takes catalog types | `etl-verify` |
| Dimension fixes, lookup default, `parse_datetime` cast | `kettle-rel/src/steps.rs`, `etl-rel/src/model.rs` (`Scd` min/max year), `pentaho-dbt/src/lib.rs`, `etl-expr/src/expr.rs` |

---

## Implementation details worth remembering

- **Both sides read the same rows by construction.** The runner dumps every source table after
  loading and before any transformation runs, and the verifier lands those dumps. It never lands
  what it believes was loaded. A loaded row the table refuses is counted and never half-loaded.
- **What counts as a source is the run's business, not the package's.** SICONV's run starts after
  the step that writes its ODS table, so the plan names `sources`, the verifier lands the run's ODS
  in place of the model that writes it, and that model is `not verified` with the reason. A table a
  step writes with no model for it (SICONV's time dimension, an Insert / Update) is landed as the
  run left it, and the report says so.
- **A ref to a plan table is not waited on.** `build_all` waited for every ref to build, and a
  landed silver table never does. A node left waiting is now a named failure.
- **Nodes come from the files, not the report.** A Pentaho dimension's stage and snapshot exist
  only as files, and two transformations writing one table share a report name while only one
  file exists. A target counts as enabled only if its file is.
- **File names follow the report.** Two steps reading files with one base name get suffixed names in
  the translation's `pentaho_files`, while the IR keeps the base name. The verifier lands under
  the report's name and generates under the IR's.
- **Kettle refuses its own line format.** A step declared `DOS` stops on a `\n` file ("DOS format
  was specified but only a single line feed character was found"). The writer follows
  `line_format`.
- **`hh` is a 12-hour clock.** A writer that silently falls back to the raw value on an unknown
  mask writes data Kettle reads leniently and Trino does not. It now refuses the source by name.

## Decisions

- **Trino `memory`, not `dbt build`** (owner, Decision 3): the same harness as Talend.
- **Docker isolation for public corpora** (owner, Decision 2): a VM path is planned for customer
  packages.
- **Constraints are the database's, not the transformation's.** `drop_constraints` lists what it
  drops, so a generated trap (null, duplicate, long value) reaches the output instead of rolling back
  Kettle's batch and leaving nothing to compare.

---

## Knowledge Captured

- **A repository's own data dump may hold no source rows.** SICONV's ODS and staging tables were
  truncated by the authors' job. Count the rows of a dump before planning to run on it.
- **A translation planned without the database catalog guesses source types.** A `bigint` money
  column typed as a decimal made every generated row fail to load. Read the sandbox database's
  catalog first (`run.py --catalog`).
- **PDI's H2 connections are written with self-closing tags and a `PORT_NUMBER` attribute** that
  wins over `<port>`. Rewrite both, or the connection still points at H2's port.
- **PostgreSQL folds Kettle's unquoted mixed-case column names** (`stateCode` → `statecode`).
- **Kettle's DimensionLookup, measured on PDI 9.4:** an empty dimension gets an unknown-member row
  (technical key 0, version 1, all null). A key's first version spans `min_year-01-01 00:00:00` to
  `max_year-12-31 23:59:59.999`. A null business key never matches, so each null row is a new
  dimension row.

---

## Files Changed

| File | Change summary |
|---|---|
| `docker/verify/*` | PDI image |
| `scripts/pentaho-sandbox/*` | runner, its tests, three plans, samples DDL |
| `crates/lakehouse-ext/src/{verify_run,pentaho_verify,talend_cmd,lib}.rs` | shared harness, Pentaho commands |
| `crates/etl-dbt/src/synth.rs`, `tools/corpus-eval/src/*` | synth moved |
| `crates/pentaho-dbt/src/lib.rs`, `tests/golden/*` | `source_reads`, dimension SQL, lookup default; goldens moved (dimension IRs, `parse_datetime` cast) |
| `crates/kettle-rel/src/steps.rs`, `crates/etl-rel/src/model.rs` | `Scd` min/max year, alternative start |
| `crates/etl-expr/src/expr.rs` | `parse_datetime` cast to `timestamp(3)` |
| `crates/etl-verify/src/{coverage,files,generate,lib}.rs` | coverage, `write_pg_csv`, `h` masks, generator unions and catalog types |
| `crates/talend-dbt/tests/fixtures.rs` | C/D pins (more rows reach probes; B unchanged) |
| `docs/pentaho-verify.md` | the command first, the manual steps as fallback |
