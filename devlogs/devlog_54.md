# Devlog 54 — Data-project documentation demo on Pagila; three fixes

**Date:** 2026-12-12
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

The user asked to see EKOS's documentation feature on an EKOS Lakehouse data project.
`docs/demos/data-project/` is the result: the whole data project, built and run for real on
Pagila, and documented with `lakehouse docs generate`:
- 240 pages, all 20 Must deliverables;
- a 146-file twin;
- every kind of `docs check` finding, demonstrated.

`run.sh` rebuilds it from no stack in 4 min 25 s. EKOS's side and its four fixes are in EKOS
devlog_397.

---

## The demo

### What was built
| Path | What |
|---|---|
| `docs/demos/data-project/README.md` | the walkthrough: result, how it works, eight steps with real output, the drift table, what people write, the bugs fixed |
| `docs/` | the generated documentation, with two hand-written notes |
| `pipeline/` | the pipeline repository it documents (no git history, no dbt `target/`, no dbt `manifest.json`) |
| `project/` | `ekos.toml` (lakehouse settings, `[[databases]]` for the live catalog, `[docs.twin]`, Pagila's licence), `lakehouse-docs.toml` |
| `transcript/` | the output of every step, home paths replaced by `~/pagila-lakehouse` |
| `run.sh` | everything, from no stack |

### Implementation details worth remembering
- **A separate stack:** compose project `ekos-dpdemo`. Pagila comes from `deploy/fixtures/pagila.sh`
  with `EKOS_LH_PG_CONTAINER`. The repository's tracked `deploy/trino/catalog/pagila.properties`
  is the catalog.
- **A read-only source role.** `doctor`'s write probe still passed until
  `REVOKE CREATE ON SCHEMA public FROM PUBLIC`: the Pagila dump leaves `public` writable by
  everyone.
- **Gold drafts need silver built first** (Trino plans the mart). The first draft was refused
  with a question, because rentals and payments in one mart repeat rows. The revenue mart then
  needed `payment.customer_id`, because Pagila's partitioned `payment` declares its foreign keys
  only on the partitions.
- **The deployed stack is declared** with `deployment = ["../deploy/docker-compose.lakehouse.yml"]`,
  a copy kept in the project. In `lakehouse-docs.toml` that key must come before `[glossary]`, or
  TOML makes it part of the glossary.

---

## Fixes

| Fix | Problem | Change |
|---|---|---|
| Deployment file label (b544d3e) | A compose file outside the pipeline repo was shown by its last three path parts, i.e. the generating machine's directories | shown as `deployment` names it; test |
| `lakehouse proposals` | branches merged into the pipeline were still listed as waiting for a merge (git keeps a branch after the merge) | `for-each-ref --no-merged=HEAD`; the test merges and expects none |
| `docs check --live` wording | printed `NewNullableColumn` | `Class::name()` in words: `new nullable column` |
| Source estate held bronze | the project's bronze SQL compiles into `"iceberg"."bronze_public".*` tables, documented as source | `estate_config` adds `<target catalog>.*` to EKOS's new `[docs-estate] exclude` for generate and check; catalog from the deployed plan, `iceberg` before one exists; test |

---

## Knowledge Captured

- **`lakehouse docs generate`'s "Proposals in the repository" counts `pipeline/proposals/*.md`,
  the proposal records, not open branches.** Two after the merges is correct.
- **Collect with `--check` exits 1 without `sqlfluff` on PATH**, because lint is "not measured".
  Install sqlfluff beside PyYAML and sqlglot to get the lint figure.
- **A run's evidence holds absolute paths** (`tables.json`: the pipeline dir). Replace them before
  publishing a pack.
- **`lakehouse docs twin --repo` writes an empty `[docs]` table before `[docs.twin]`.** Harmless;
  noted in EKOS TODO.

---

## Files Changed

| File | Change summary |
|---|---|
| `docs/demos/data-project/**` | the demo (new) |
| `docs/demos/README.md` | a row for it |
| `crates/lakehouse-ext/src/docs.rs` | `estate_config` / `target_excluded` for generate and check; `--live` finding in words; test |
| `crates/lakehouse-ext/src/console.rs` | `proposals` skips merged branches; test |
| `Cargo.lock` | ekos → 6f2bc122 |
