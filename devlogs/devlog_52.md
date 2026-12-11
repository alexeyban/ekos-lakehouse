# Devlog 52 — Solution architecture and operations documentation (EKOS RFC 0295)

**Date:** 2026-12-11
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

lakehouse-docs now writes the 17 pages of EKOS RFC 0295 (EKOS side: devlog_395):
- source systems;
- the logical data flow, integration patterns, data lifecycle and consumers;
- C4 context, containers and components;
- deployment, security, technology stack, NFRs and capacity;
- monitoring, one runbook per pipeline, backup and recovery, CI/CD.

`lakehouse runs --json` is new. It lists every recorded run, so a runbook can give a median and a p95.

Three fixes found on the way:
- The platform ADRs of RFC 0296 never showed their plan settings, because the lookup used kebab-case keys. Fixed.
- The publisher test's fake Confluence ignored paging. Once the tree passed 100 pages, the test looped forever.
  Fixed.
- The fixture now has run history, Superset dashboards, a compose file and a CI workflow.

---

## EKOS RFC 0295 — solution architecture and operations

### What was built

| Component | Change |
|---|---|
| `tools/lakehouse-docs/lakehouse_docs/solution.py` (new) | the 17 pages; deployment-file reading (compose, Helm values, Terraform); run history (`Runs`: wall time per run, nearest-rank percentile) |
| `crates/lakehouse-ext/src/{lib,monitor}.rs` | `lakehouse runs [--json]` (catalogue class read): `monitor::run_history`, ordered by layer, table, time |
| `crates/lakehouse-ext/tests/runs.rs` (new) | a failed run is history too; order |
| `lakehouse_docs/{collect,project,config}.py` | `runs.json`, `dashboards.json`, `dbt_version` from the manifest; `deployment`, `external-systems`, `[nfr]` |
| `lakehouse_docs/pages.py` | the old runbook removed (now `operations/runbooks/`, with `runbook.md` as a pointer); credentials and the security paragraph moved to `architecture/security.md`; links to the new pages |
| `lakehouse_docs/governance.py` | platform ADR settings read in snake_case (the bug above) |
| `tests/test_solution.py` (new, 9 tests), `tests/test_publishers.py` (paging fake), `tests/test_generate.py` | |
| fixtures | `evidence/runs.json` (3 runs × 16 table-layers, one failure), `evidence/dashboards.json`, `pipeline/deploy/docker-compose.yml`, `pipeline/.github/workflows/dbt.yml` |

### Implementation details worth remembering

- **Technology comes from the image first,** then the build context, then the service name.
  - `lh-polaris-setup` runs `alpine/curl`.
  - Matching the name first called it Polaris.
- **Delivery guarantees come from the generated SQL,** not from assumptions.
  - Full: `CREATE OR REPLACE TABLE … AS SELECT`, one commit.
  - Incremental: `INSERT … WHERE {{watermark}} IS NULL OR w >= {{watermark}}`. That is at least once at the
    boundary, and silver deduplicates.
  - Deletes: tombstone rows, with the mass-delete guard.
- **`full-refresh-max-rows` is a warning threshold,** not a split. Above it, the plan notes "declare and prove a
  watermark".
- **Snapshot retention** is read from the generated `maintenance.sql`: `expire_snapshots(retention_threshold => '7d')`.

### Decisions

- **A new `lakehouse runs` command rather than reading the ledger from Python.**
  - lakehouse-docs never opens the ledger; it reads only the evidence `collect` writes.
  - The history is an existing set of facts, just not exposed until now.
- **Mermaid C4, each diagram followed by a table.** EKOS's SVG renderer is Rust and not reachable from the generator.
  The table carries the same elements for a wiki whose Mermaid has no C4.

---

## Knowledge Captured

- **Mermaid C4 arguments are split on commas, even inside quotes.** Labels replace `,` with ` ·` and drop backticks.
- **TOML keys after a `[table]` header belong to that table.** A test that appended `deployment = …` after `[sla]`
  put it inside `[sla]`. Prepend top-level keys.
- **Fakes must page as the real service does.** A fake search that returns everything on every page makes a correct
  paging loop run forever.
- **A Python test that hangs at 100 % CPU may be an endless request loop.** `py-spy` needs root here. Use
  `python -X faulthandler` with `faulthandler.dump_traceback_later(30, exit=True)`.

---

## Files Changed

| File | Change summary |
|---|---|
| `tools/lakehouse-docs/lakehouse_docs/solution.py` | new |
| `tools/lakehouse-docs/lakehouse_docs/{pages,governance,collect,project,config,specs}.py` | see above |
| `tools/lakehouse-docs/tests/*` and `tests/fixtures/*` | new tests and fixtures |
| `tools/lakehouse-docs/README.md` | documented |
| `crates/lakehouse-ext/src/{lib,monitor,docs}.rs`, `tests/runs.rs` | `lakehouse runs`; `solution.py` embedded |
| `Cargo.lock` | EKOS bumped |
