# Devlog 53 — Machine-readable twin, OpenLineage export, `lakehouse docs check` (EKOS RFC 0297)

**Date:** 2026-12-11
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

The last of the data-project series. The EKOS side is in devlog_396.

lakehouse-docs:
- writes the data product's part of `_model/`:
  - one YAML per dataset;
  - `stm.csv`, the registers and the ids;
  - one OpenLineage RunEvent per job;
  - a manifest.
- validates the OpenLineage files against the published schemas. They are vendored, and a new CI workflow runs the
  tests.

The three publishers send the twin only with `--twin attach`.

ekos-lakehouse:
- `lakehouse docs generate` now runs the check after generating;
- new `lakehouse docs check [--live]` and `lakehouse docs twin --repo|--wiki|--both|--none`;
- the Documentation page offers the twin choice and shows the last check.

Results:
- Pagila: 40 twin files; a rerun writes nothing.
- Combined iDempiere + Pagila tree: 17 OpenLineage documents, 0 invalid.

---

## EKOS RFC 0297 — lakehouse side

### What was built

| Component | Change |
|---|---|
| `lakehouse_docs/twin.py` (new) | `Twin`: bronze / model datasets (type, nullability, logical type, class, definition, value domain, rules, inputs, steward, registration status, page, specification), `stm.csv` from the lineage, registers, OpenLineage (`schema` + `columnLineage` facets, `jobType`, `documentation` "design-time"), manifest |
| `lakehouse_docs/generate.py`, `__main__.py` | `_write_twin` (changed files only, stale files from the old manifest removed), `--no-twin` |
| `lakehouse_docs/{pages,governance}.py` | the build keeps `processing`, `dq_rules` and `classification` for the twin; the metadata page describes the twin; the lineage page says the OpenLineage files are design-time |
| `publish/wiki_common.py` + the three publishers | `--twin attach|skip` (default skip): Confluence and Azure DevOps attach `model__<path>` files, GitHub writes `_model[-<prefix>]/` and refuses a folder it did not write |
| `crates/lakehouse-ext/src/docs.rs` | `publisher_args(…, twin)`; generate → EKOS check → `check.json`; `check` (with `--live`: `changes::diff` of the deployed plan against a plan built from the live catalog, nothing recorded); `twin`; summary fields `twin`, `check`; `twin.py` embedded |
| `crates/lakehouse-ext/src/{lib,console}.rs` | `docs check` (external), `docs twin` (admin); four twin actions (the two that publish ask to confirm) and Check |
| `tests/test_twin.py` (new, 6), `tests/test_publishers.py` (+1), `tests/fixtures/openlineage/` (vendored schemas + README) | |
| `.github/workflows/lakehouse-docs.yml` (new) | the tests in CI; the repository had no workflow before |

### Implementation details worth remembering

- **OpenLineage is static, so the event says so.**
  - `eventType` is `OTHER`.
  - `eventTime` is the epoch.
  - `runId` is a UUID v5 of the job.
  - The `documentation` facet says it is design-time lineage.
  - Dataset namespace: `trino://<host>` from the collected settings, else `trino`. Name:
    `<catalog>.<schema>.<table>`.
- **Validation needs no network.** `referencing.Registry` maps each schema's `$id` URL to the vendored file. Each facet
  is validated against its own schema, because the core schema only checks the base facet fields. A broken event
  and a broken facet were both confirmed to fail.
- **`--live` builds the live plan without `fresh()`.** `fresh()` records the source's capabilities as facts, and a
  check must write nothing.

### Decisions

- **lakehouse-docs always writes the twin unless `--no-twin`.**
  - Writing into the pipeline repository is not publishing.
  - Publishing is what the choice governs, and the publishers default to skip.
- **`--live` is not tested against a source here.** The local stack was down. The comparison is `changes::diff`, the
  same function the start-of-run sync uses.

---

## Knowledge Captured

- **`ids.json` in the twin needs `sort_keys`.** Ids reserved during a run are in insertion order, while those loaded
  from disk are sorted. Without sorting, the second run rewrote the file.
- **The documentation's own `ids.json` is the same data with keys sorted,** so the two files agree.

---

## Files Changed

| File | Change summary |
|---|---|
| `tools/lakehouse-docs/lakehouse_docs/twin.py` | new |
| `tools/lakehouse-docs/lakehouse_docs/{generate,__main__,pages,governance}.py` | twin writing, pages |
| `tools/lakehouse-docs/publish/*` | `--twin attach|skip` |
| `tools/lakehouse-docs/tests/*`, `tests/fixtures/openlineage/*` | tests, vendored schemas |
| `tools/lakehouse-docs/README.md` | documented |
| `crates/lakehouse-ext/src/{docs,lib,console}.rs` | check, twin, publish flag, console |
| `.github/workflows/lakehouse-docs.yml` | new |
| `Cargo.lock` | EKOS bumped |
