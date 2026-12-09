# Devlog 40 — Run-time values, partitions and a Dagster run of fixture B (EKOS RFC 0285, S9)

**Date:** 2026-12-09
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

A value a job reads only at run time is now a dbt var, read through the `ekos_var` macro, which prints a typed
literal. Every Talend context variable a model reads becomes one, and so does a Kettle `${VARIABLE}` or Get
variables field. Plumbing (`tContextLoad`, Block until steps finish) is counted `orchestrated`. A folder named by
the run's day becomes a daily Dagster partition, a `tFlowToIterate` into a child job a dynamic one. Fixture B's
ODS jobs ran as a daily-partitioned Dagster asset on the real lakehouse stack. Both runs match `talend verify`
model for model. Pentaho went from 3 562 to 5 611 translated steps on the corpus. Running on Iceberg with real dbt
found five defects that the verifier's memory catalog and its emulation of dbt had hidden. All are fixed.

---

## RFC 0285 — orchestration and run-time values

### What was built

| Component | File |
|---|---|
| `Expr::Var`, `var_call`, `typed_var_call`, `render_value` / `accepts` (the macro's rule in Rust), `RunValue` | `crates/etl-expr/src/var.rs`, `expr.rs` |
| Fidelity `orchestrated`, `Op::Orchestration` | `etl-expr/src/semantics.rs`, `etl-rel/src/model.rs` |
| The `ekos_var` macro, the orchestration manifest (`Manifest`, `Var`, `Partition`, `Dependency`), `substitute` | `crates/etl-dbt/src/orchestration.rs` |
| Holes `{{<source>}}` in source SQL placed as vars (a literal, part of a literal, a bare number); anything else refused | `etl-dbt/src/source_sql.rs` (`to_trino_with`) |
| `engine_sql_with` (vars given) — `engine_sql` substitutes defaults, so every gate sees the job's SQL | `etl-dbt/src/lib.rs` |
| Partitioned Dagster assets (landing multi-asset + `dbt_assets` per partition), loaded by the template | `etl-dbt/src/etl.py`, `bronze/src/dagster.py` |
| Talend: context → `context__x` in expressions; queries folded keeping context holes where they are values; `tContextLoad` and `tFlowToIterate` → `tRunJob` orchestrated | `talend-rel/src/expr.rs`, `lower.rs` |
| Talend: daily partition from a `tFileList` directory with `TalendDate.getDate(…)`; dynamic partition from `tFlowToIterate` → `tRunJob` (`CONTEXTPARAMS`) | `talend-dbt/src/lib.rs` |
| Kettle: Get variables, System info with no input, Block until steps finish with no input, `${VAR}` with no static value in Table input | `kettle-rel/src/steps.rs` |
| `lakehouse talend land` / `talend check-built`; `verify_run::compare_built`, `run_inputs`; inserts batched by size | `lakehouse-ext/src/talend_cmd.rs`, `verify_run.rs`, `lib.rs` |
| `corpus-eval talend --locale`; the assembled repository includes bronze's files (lock, Dagster definitions) | `tools/corpus-eval` |
| The exit-check demo | `scripts/etl-orchestration/fixture-b-daily.sh` |
| Tests: macro rule, call round trip, manifest; hole placement and refusals; Kettle run-time steps; fixture B's partition; macro vs real dbt + Trino (`EKOS_DBT`, `EKOS_RFC0285_TRINO_URL`) | `etl-dbt` unit + `tests/ekos_var_live.rs`, `kettle-rel/tests/ir.rs`, `talend-dbt/tests/fixtures.rs` |
| Guide | `docs/etl-orchestration.md` |

### Numbers

| | Before | After |
|---|---|---|
| Pentaho translated / (translated + root causes) | 3 562 / 6 802 | 5 611 / 8 902 |
| Pentaho, PostgreSQL mode | 3 452 / 6 724 | 5 436 / 8 773 |
| Talend translated / components | 2 368 / 3 521 | 2 458 / 3 521 |
| «run-time values are not translated yet» / «Get variables is not translated yet» | 764 / 68 | 0 / 0 |
| Talend `tContextLoad` gaps | 90 | 0 |
| `orchestrated` | — | 91 Talend, 180 Pentaho |
| `dbt parse` | 125 of 125 | 125 of 125 |

Moves: transmart 290 → 1 865 translated, oVirt 339 → 372, nms-mis 351 → 402, national-voter-file 27 → 81. One
regression row, explained: MARLO-BI's enabled silver models 239 → 234 — `stg_pre_group_sdg`'s writer now has a
model (its `${START_YEAR}` inputs translate), disabled by `group_concat`, and its readers follow it.

### The demo

`fixture-b-daily.sh`: the lakehouse compose stack, the Dagster image, fixture B's repository from `corpus-eval
talend --locale fr_FR`, the S8 Linux run's inputs as two day folders. The calendar workbook is landed and built
first (a fixed path, not partitioned). Partition 2026-12-08: `land` + 14 dbt nodes, PASS=14;
`check-built --legacy-run r1`: 3 equal, 0 differ, 12 not verified. Partition 2026-12-09: PASS=14;
`check-built --legacy-run r2`: 1 equal, 2 differ, 12 not verified. Both are identical, model for model, to
`talend verify`'s report for the same run, including the run-2 differences (the Talend jobs' own errors). About 40
seconds per partition.

### Implementation details worth remembering

- `ekos_var` prints a **typed literal**, never raw text: text quoted (`'` doubled), a number / timestamp /
  boolean checked against a pattern, else `exceptions.raise_compiler_error` naming the variable. The default is in
  each call, so a model is self-contained and `engine_sql` can substitute it. Checked against real dbt + Trino,
  case by case, refusals included.
- A var with **no default** is `CAST({{ ekos_var(…) }} AS <type>)`: an untyped `NULL` cannot be a table's column.
- Context holes in a query are kept **per occurrence**: inside quotes, or bare with a numeric context type → a var;
  anywhere else (a schema, a table name) folded to the default. Otherwise fixture B's
  `"{{context.schema_ods}}"."ODS_CLIENT"` disabled four silver models.
- A Kettle hole is `{{${NAME}}}` — three braces. The first version cut it at the first `}}` and reported
  `${START_YEAR` as unknown, and the reason, with its braces, reached a disabled model's comment, where dbt
  rendered it as Jinja: five Pentaho packages stopped parsing. Holes of known sources are now matched by their
  whole text, and a reason never carries a brace.
- The Dagster template change is generic: `definitions.py` loads `dagster/etl.py` when it exists and excludes its
  models from the `silver` asset; the template's bytes changed once for every plan (the RFC 0255 digests were
  re-recorded; nothing else moved). Partitioned assets are their own groups (`etl`, `etl_landing`): one job cannot
  hold differently partitioned assets.
- `land` replaces only the sources the folder has files for: a workbook read from a fixed path keeps its rows.

### Decisions

- **Context: all variables a model reads** (the owner), not only replaceable ones; deployment facts stay folded.
- **Demo on fixture B's daily load**, not a corpus `tFlowToIterate` over files (each reads NetCDF, REST or a
  fetched file). TSUNAMI_BUOYS's dynamic partition is generated and validated by Dagster, not run.
- **Landing through the binary** (`talend land`) rather than a Python port: production and verification land with
  one parser. The lakehouse Dagster image already runs `ekos-lakehouse`.
- The relational **join mapping** of `tFlowToIterate` (§4) is not built; the RFC's result says so.

---

## Knowledge Captured

- **Iceberg reserves `$path`** (a hidden column): a table with a user column of that name cannot be created. Landed
  Talend files now use `ekos_file`.
- **dbt `check` snapshots and upper-case `check_cols` on Trino:** dbt compares `check_cols` with the target's column
  names as text; Trino stores them in lower case, so every check column looks newly added, the change condition
  becomes `TRUE`, and every row gets a new version each run. Write `check_cols` in lower case.
- **A blocking HTTP client on the CLI's tokio runtime** stalls after a few requests in release builds (debug builds
  panic: "Cannot drop a runtime in a context where blocking is not allowed"). Every lakehouse command that uses
  `ekos_lakehouse_trino::Client` must run under `tokio::task::block_in_place` (or `off_runtime`).
- **Dagster daily partitions end yesterday** by default; a job that reads today's folder needs `end_offset=1`.
- **Iceberg commits once per `INSERT`:** land in statements of about 256 KiB, not fixed row counts.
- The verifier's memory catalog and its emulation of dbt's second build hid three of these five. A run through
  real dbt on Iceberg is worth more than another harness feature.
- Fixture B's CUSTOMER file ends lines with CR alone; the Talend parser and the lander handle it.

---

## Files Changed

| File | Change summary |
|---|---|
| `crates/etl-expr/src/{var.rs,expr.rs,semantics.rs,lib.rs}` | `Expr::Var`, `RunValue`, macro rule, `orchestrated` |
| `crates/etl-rel/src/{model.rs,render.rs}` | `SourceQuery::Sql.vars`, `Op::Orchestration` |
| `crates/etl-dbt/src/{orchestration.rs,etl.py,source_sql.rs,lib.rs}`, `tests/ekos_var_live.rs` | macro, manifest, Dagster assets, holes, `engine_sql_with` |
| `crates/kettle-rel/src/{steps.rs,build.rs}`, `tests/ir.rs`; `crates/kettle-expr/src/lib.rs` | Kettle run-time steps |
| `crates/talend-rel/src/{expr.rs,lower.rs}`, `tests/{fixtures,phase2}.rs` | context vars, `tContextLoad`, `tFlowToIterate` → `tRunJob`, `ekos_file` |
| `crates/talend-dbt/src/{lib.rs,patterns.rs,verify.rs}`, `tests/fixtures.rs` | partitions, manifest, lower-case `check_cols`, typed NULL as NULL |
| `crates/pentaho-dbt/src/lib.rs` | `to_trino_with`, manifest, lower-case `check_cols` |
| `crates/etl-verify/src/{files,generate}.rs`, tests | `ekos_file` |
| `crates/bronze/src/dagster.py` | loads `etl.py`; `EKOS_DBT_VARS` |
| `crates/lakehouse-ext/src/{talend_cmd,verify_run,lib}.rs`, `tests/fixtures/rfc0255/*.sha256` | `talend land` / `check-built`, size batching |
| `tools/corpus-eval/src/{dbt,talend,main}.rs`, `scoreboard.json` | bronze files in the repository, `--locale`, rerun |
| `scripts/etl-orchestration/fixture-b-daily.sh` | the demo |
| `docs/etl-orchestration.md`, `README.md` | guide |
