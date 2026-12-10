# Devlog 47 — Pentaho models built by dbt on Iceberg (EKOS RFC 0291)

**Date:** 2026-12-10
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

A translated Pentaho package now runs the way a customer would deploy it:
- dbt itself builds it on Apache Iceberg, through Dagster, from the pipeline repository EKOS writes;
- `check-built` compares what dbt built with what Kettle wrote in the sandbox.

Until now, Pentaho models were built only by `verify`'s own harness, in Trino's memory catalog.

On CCAFS (GPL-3.0, 214 transformations), the whole chain took about 2 minutes:
- dbt on Iceberg built the same models as before;
- all 151 target tables got the same result as the in-memory verify: 23 equal, 15 order-dependent,
  2 differ, 111 not verified.

---

## RFC 0291 — Pentaho on Iceberg

### What was built

| Component | File |
|---|---|
| `pentaho repo <pkg> --run --out`: the pipeline repository `verify` checks (the run's catalog applied), with the bronze lock, Dagster definitions and silver dbt project | `crates/lakehouse-ext/src/pentaho_verify.rs` (`repo`, `repo_files`) |
| `pentaho land <pkg> --run --trino-url [--catalog]`: run 1's source tables and files into the lakehouse, replaced | `pentaho_verify.rs` (`land`, `in_lakehouse`) |
| `pentaho check-built <pkg> --run --trino-url [--catalog]`: dbt's tables vs the run's dumps, written to `<pkg>.built.json` | `pentaho_verify.rs` (`check_built`) |
| `verify`'s set-up shared by all four commands | `pentaho_verify.rs` (`RunSetup`, `run_setup`) |
| A target dbt did not build is "not verified" with the engine's reason, instead of an error | `crates/lakehouse-ext/src/verify_run.rs` (`compare_built`, `short_error`) |
| Commands, catalogue classes (`repo` local, `land` and `check-built` external) | `crates/lakehouse-ext/src/lib.rs` |
| The chain on the lakehouse stack | `scripts/etl-orchestration/ccafs-iceberg.sh` |
| Guide | `docs/pentaho-verify.md` |

### Results (CCAFS, sandbox run `run-all7`)

| Check | Result |
|---|---|
| `repo` | 1,157 files; 212 models enabled of 404 |
| `land` | 117 source tables into Iceberg in 30 s. One is not landed: `information_schema.tables`, which the run does not dump |
| dbt build on Iceberg, by hand | PASS=132, ERROR=20, SKIP=50, the same as the 132 built and 80 failed of the in-memory verify |
| Dagster, `ccafs-iceberg.sh` | PASS=170 (models and tests), ERROR=20; the run ends in `RUN_FAILURE` because 20 models fail |
| `check-built` | 23 equal, 2 differ, 111 not verified, 15 order-dependent; control passed. All 151 tables match `verify` table by table |
| In-memory verify after the refactor | Summary and every table identical to before |
| Tests | 587 pass; clippy and fmt are clean |

The translator did not change, so no corpus scoreboard run was needed.

### Decisions

- **One set-up for four commands.** `run_setup` reads the plan, manifest, probes and catalog, and swaps in
  the run's table for a plan source that a model writes. `verify`, `repo`, `land` and `check-built` all use
  it, so what is deployed cannot drift from what was verified.
- **Dagster selects the package's models only**, with `not group:silver and not group:bronze and not
  group:lakehouse`. The landed tables stand in for the silver models: there is no bronze to build them from.

---

## Knowledge Captured

- **`PentahoLander::land(…, replace = true)` means run 2.** It reads `sources/r2`, so for run 1 nothing
  landed. `land` calls `land_files` and `land_tables(h, "r1", true)` directly.
- **`compare_built` assumed every target was built.** That held for Talend, where every model built. A
  Pentaho package builds only in part, and the first `check-built` stopped at `TABLE_NOT_FOUND`.
- **Dagster's `dbt build` runs the tests too.** Its PASS count (170) is models plus tests; `dbt build
  --exclude resource_type:test` gave 132.
- **The Dagster image was never built on this machine.** `docker build -t ekos-lakehouse/dagster:1.13.26
  deploy/dagster` takes a few minutes.

---

## Files Changed

| File | Change |
|---|---|
| `crates/lakehouse-ext/src/pentaho_verify.rs` | `RunSetup`, `repo`, `land`, `check_built` |
| `crates/lakehouse-ext/src/verify_run.rs` | unbuilt targets are not verified; `short_error` |
| `crates/lakehouse-ext/src/lib.rs` | three commands and their classes |
| `scripts/etl-orchestration/ccafs-iceberg.sh` | new |
| `docs/pentaho-verify.md` | section "Built by dbt on Iceberg" |
| `devlogs/devlog_47.md` | this |

---

## Addendum — found recording the CCAFS demo (same day)

The narrated demo (a fresh workspace, a fresh sandbox run, then the Iceberg chain) reproduced every number above.
It also found two defects, both fixed here:

| Defect | Fix |
|---|---|
| `ccafs-iceberg.sh` found its repository through `dirname $0`. Called through a symlink to `scripts/`, that was the caller's directory, so the binary was not found | `readlink -f "$0"` |
| The evidence pack recorded the lakehouse commit of an earlier build (`2b2d50b` for a binary built at `e99182e`). `build.rs` re-ran only when `.git/HEAD` changed, and a commit on the same branch does not change it | also watch `.git/refs/heads` and `.git/packed-refs` |

Known and not fixed here, in core EKOS: two recovered Kettle source names keep a trailing `;` from the step's SQL
(`results_dashboard_powb_milestones_info;`), so name-based lineage linking finds no table for them.
