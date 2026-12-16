# Devlog 57 — the `cdc` load mode (EKOS RFC 0303, 0304)

**Date:** 2026-12-16
**PRs:** — (direct to main)
**Branch:** main

---

## Summary

An Oracle source can be streamed into bronze. Where ekos-cdc's preflight passes, `lakehouse plan`
proposes a third load mode, `cdc`, for every keyed table without a LOB column. `generate` writes
`cdc/<source>.properties`. `lakehouse cdc run` creates the tables and runs ekos-cdc, whose Iceberg sink
appends to them, and records `LakehouseCdcProgress` facts. `reconcile` waits for bronze to reach the
source's current SCN. Silver and gold are unchanged. On the iDempiere testbed (Oracle XE 21c), an
invoice created, changed and deleted in iDempiere's web UI reached bronze about 15 s after each save.
849 of the 850 streamed tables reconciled green. EKOS devlog_405 has the full run.

## What was built

| Piece | Where |
| --- | --- |
| `LoadMode::Cdc` (`versioned()`), no `load.sql`, `create.sql`/`schema.sql` as for incremental | `crates/bronze/src/{mode,render}.rs` |
| `CdcTarget` in `PlanSettings` (not written when unset: every existing lock is byte-identical), `properties()`, `not_streamable()` | `crates/bronze/src/cdc.rs` |
| Operator change `--cdc` (`ModeChoice::Cdc`) | `crates/bronze/src/extraction.rs`, `lib.rs` |
| Silver: `cdc` like keyed incremental; SCD2 strategy `check` | `crates/silver/src/lib.rs` |
| `[extensions.lakehouse.cdc]` (`CdcSettings`, `Settings::cdc_target`) | `crates/lakehouse-ext/src/settings.rs` |
| Preflight via `ekos-cdc preflight --json`, the plan proposal, `cdc preflight|run|status|resnapshot`, progress facts, the reconcile wait | `crates/lakehouse-ext/src/cdc.rs`, `lib.rs` |
| Dagster: a `cdc` table is created and evolved, loads nothing, still reports and reconciles | `crates/bronze/src/dagster.py` (RFC 0255 goldens re-recorded: only `definitions.py` changed) |
| Guide | `docs/cdc.md` |

## Implementation details worth remembering

- **Who calls ekos-cdc.** The preflight runs `ekos-cdc` as a child process, and a missing binary is a
  preflight that did not pass, with the reason. Before a plan exists, `cdc preflight` checks the
  schemas (`ADEMPIERE\..*`).
- **Restarts are cheap.** `cdc run` reads `information_schema.columns` once per namespace and touches
  only tables that are missing or lack a planned column. A restart of 850 tables takes seconds; the
  first run took about 15 minutes, one statement at a time.
- **The reconcile wait uses ekos-cdc's stored offset.** ekos-cdc writes it only after its sink
  committed. A table's `commit_scn` moves only when that table changes, so it cannot be the signal.
- **The signal table is excluded from bronze** (`ekos.sink.iceberg.exclude`). `cdc resnapshot` runs
  `ekos-cdc signal` as the capture user. The lakehouse's own source session is read-only.
- **Variable names.** The capture password's default variable is `ORACLE_CDC_PASSWORD`, because ekos-cdc
  reads every `EKOS_CDC_*` variable as a configuration key.

## Files Changed

| File | Change summary |
| --- | --- |
| `crates/bronze/src/{cdc,mode,render,plan,extraction,lib}.rs`, `dagster.py` | the mode, the target, rendering |
| `crates/silver/src/lib.rs` | `cdc` handled as keyed incremental |
| `crates/lakehouse-ext/src/{cdc,settings,extraction,console,plan_cmd,writer_warnings,lib}.rs` | plan proposal, commands, settings |
| `crates/lakehouse-ext/tests/*`, `examples/fixture-engine/tests/fixture.rs` | `load_sql` is an `Option` now; RFC 0255 goldens |
| `docs/cdc.md`, `README.md` | guide and status |
