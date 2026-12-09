# Devlog 39 — Talend jobs on Linux: build, run, verify, and the Studio's generator (EKOS RFC 0284, S8)

**Date:** 2026-12-09
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

`talend verify` no longer needs the Windows VM. `scripts/talend-sandbox/run.py` runs a project's jobs in
Docker on Linux. Fixture B matches the saved VM run in all 252 table dumps, and the verify report is the same.
Jobs are built from what a project ships (jars, classes, or the Java its Studio generated). A project of `.item`
files only goes through Talend Open Studio's own code generator, run headless (`codegen.py`); fixture B built
that way matches too. oVirt DWH runs one pass of its history ETL on generated engine data; its nine enabled gold
models are not verified yet, each for a named reason. Running found six defects, all fixed with tests (EKOS
RFC 0284's result lists them).

---

## RFC 0284 — the Talend Linux runner

### What was built

| Component | File |
|---|---|
| Payload builder (built jar → classes → generated Java, `javac` offline; libraries by origin) | `scripts/talend-sandbox/build.py` |
| Linux runner (`--catalog`, `databases`, `load`, `context_params`, `timezone`, `calls`, `closing_sleep`, `drop_constraints`, `@plan/` SQL) | `scripts/talend-sandbox/run.py` |
| Run vs run comparison | `scripts/talend-sandbox/compare_runs.py` |
| The Studio's code generator, headless | `scripts/talend-sandbox/codegen.py`, `docker/verify/talend-codegen/` |
| Pinned libraries and their fetch | `scripts/talend-sandbox/talend-libs.lock`, `fetch-libs.sh`, `codegen-libs.json` |
| oVirt plan and seeds | `scripts/talend-sandbox/ovirt.json`, `ovirt-engine-seed.sql`, `ovirt-history-seed.sql` |
| VM runner builds its payload with `build.py` | `scripts/talend-sandbox/run.sh` |
| `talend build-inventory`, `talend plan-verify` | `crates/lakehouse-ext/src/talend_plan.rs` |
| `talend gen-inputs --catalog --create-in`: database rows, DDL, `uuid` ids, not-null columns | `crates/lakehouse-ext/src/talend_cmd.rs` |
| `talend verify`: synthetic source plan, sources landed from the setup dump, Linux paths | `talend_cmd.rs` |
| Synthetic plans moved from corpus-eval | `crates/talend-dbt/src/verify.rs` |
| A second, disabled writer of a table → not verified | `crates/lakehouse-ext/src/verify_run.rs` |
| `GenOptions::not_null`; no value at a "no limit" length | `crates/etl-verify/src/generate.rs` |
| A zero UTC offset compares as the naive timestamp | `crates/etl-verify/src/compare.rs` |
| A date context stored as `pattern;value`; a typed null for an empty tMap column | `crates/talend-rel/src/{expr,lower}.rs` |
| Guide | `docs/talend-verify.md`, README |

### Numbers

| Check | Result |
|---|---|
| Fixture B, Linux vs VM (`b-20261122-1804`), runs 1–2 | 252/252 dumps equal (clock columns left out); verify report identical |
| Fixture B, generated inputs (`b-gen-20261208d`) | 132/132; report byte-identical |
| Fixture B compiled from the shipped generated Java | 252/252 |
| Fixture B generated from `.item` files by `codegen.py` | 14/14 jobs; 252/252 |
| oVirt, built from `etl_export` | 16/16 jobs; one pass, 4 entries + 8 child jobs, exit 0 |
| oVirt, enabled gold models | 0 compared: 5 two-writer tables, 3 ambiguous lookup SQL, 1 upstream |
| Pentaho S6 reports after the shared-harness change | samples, SICONV, TPC-DI byte-identical |
| Tests | 542 pass (workspace), runner unit tests pass |
| Corpus scoreboard | unchanged totals (Talend 2 368 / 3 521, `dbt parse` 99/99 and 13/13 ×2); `compare`: no regression, oVirt enables 87 silver models (86): the typed null |
| `codegen.py` on fixtures C and D (commercial Studio, 2023–2025 patches) | 12 of 50 jobs; 21 compile errors, 15 unmapped libraries, 2 the project's `Numeric` routine |

---

## Knowledge Captured

- A Talend job's localhost is the sandbox database when the job container joins the database container's
  network namespace (`--network container:<pg>`); the database's network is `--internal`.
- `getAbsolutePath()` of `C:/x` on Linux is `<cwd>/C:/x`: Windows jobs find inputs placed at that text.
- A parent job runs its children's classes in its own JVM (`tRunJob`): compile every job package of the
  project, put all job jars on the classpath, and record children (`calls`) from the parent's log (field 6 of a
  Talend log line is the job).
- Talend's `Integer.MAX_VALUE` length means "no limit"; a `tMap` that copies a nullable input into a
  non-nullable `id_Short` dies on a null.
- The Studio's code generator: see EKOS devlog_382 for the headless recipe and its traps.

---

## Files Changed

See the table above; also `tools/corpus-eval/src/talend.rs` (calls the moved synthetic plans),
`tools/corpus-eval/scoreboard.json` (rerun), `crates/etl-verify/tests/*`, `crates/talend-rel/tests/phase2.rs`.
