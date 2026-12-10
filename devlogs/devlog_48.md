# Devlog 48 — Step 2 writes one documentation tree (EKOS RFC 0292, P1)

**Date:** 2026-12-10
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

`lakehouse docs generate` (workflow step 2) used to write only the source-estate pages. It now writes one tree
through EKOS's new `--layout data-project` (EKOS RFC 0292, devlog_391):
- the source estate goes under `source/`;
- once the pipeline repository exists, lakehouse-docs' pages are composed in;
- `coverage.md` lists every standard deliverable.

The lakehouse-docs generator is compiled into the binary, as the publishers already were. Its "Generated: today" row
is gone, so a rerun on the same ledger and pipeline writes nothing. All three publishers take the composed tree
unchanged: 952 pages from iDempiere with the Pagila fixture as pipeline, through the GitHub, Azure DevOps and
Confluence publishers, and a second publish changes nothing.

---

## EKOS RFC 0292 P1 — the lakehouse side

### Problem / motivation

RFC 0292 composes the estate and lakehouse-docs into one tree, but public EKOS never runs lakehouse-docs. The
extension has to run it and pass its output to the composer.

### What was built

| Component | What |
|---|---|
| `lakehouse-ext/src/docs.rs` `GENERATOR` | The `lakehouse_docs` package via `include_str!`, written to `<state>/lakehouse/docs/generator/` before each run |
| `stage_lakehouse_docs` | With `pipeline/lakehouse.lock.json` present, runs `python -m lakehouse_docs generate` into `<state>/lakehouse/docs/staging` (evidence from `<pipeline>/docs/_evidence` when `collect` wrote it) |
| `generator_python` | The `python` setting, else the first of `python3`, `python3.13`, `python3.12`, `python3.11` that has PyYAML, sqlglot and `tomllib` |
| `generate` | `ekos::commands::docs_project::generate(…, level, [("lakehouse-docs", staging)])`; `[extensions.lakehouse.docs] profile` sets the level |
| `read_record` | The data-project record first, the estate record for a project last generated before this |
| `show` | A `generator` line: which interpreter runs lakehouse-docs, or what is missing |
| `lakehouse_docs/pages.py` | "Generated: <today>" → "Pipeline commit date" |
| Tests | the compiled-in generator lists every module of the package; `profile` reads; the home has no run date; `EKOS_COMPOSED_DOCS=<tree>` runs all three publishers on a composed tree, twice |

### Implementation details worth remembering

- **No pipeline, or no usable Python: the step still succeeds.** It prints why and the tree covers the source only.
  A lakehouse-docs run that fails is an error.
- **The output directory stays `docs/estate`.** EKOS now also deletes pages carrying `ekos_estate_version:`, so the
  old root-level estate pages there (`data-model/…`) go instead of being published beside `source/data-model/…`
  (EKOS `b5c9bbe9`).
- The staging directory is kept between runs. lakehouse-docs rewrites only changed pages and deletes its own stale
  ones, so the second run writes nothing in either stage.

### Decisions

- **The default directory was not renamed.** A new default would leave the old directory behind, and existing wiki
  set-ups point at `docs/estate`.
- **Interpreter fallback.** This machine's `python3` is 3.10 (no `tomllib`). Asking every operator to set `python`
  would fail the first run for most of them.

---

## Knowledge Captured

- **The Azure DevOps and Confluence publishers' `--dry-run` still reads the wiki over HTTP** (it has to know what
  exists), so a dry run is not an offline check. Use the `FakeAzureWiki` / `FakeConfluence` servers of
  `tests/test_publishers.py`. The GitHub publisher clones even in a dry run; give it `--remote <bare repo>`.
- The GitHub publisher refuses to overwrite a `Home.md` it did not write. Use `--prefix` on a wiki that already has
  one.
- The publishers' tests need `responses`, which `requirements.txt` does not list.

---

## Files Changed

| File | Change summary |
|---|---|
| `crates/lakehouse-ext/src/docs.rs` | Generator compiled in, staging, composition, record, `profile`, `show` line, tests |
| `tools/lakehouse-docs/lakehouse_docs/pages.py` | Pipeline commit date instead of the run date |
| `tools/lakehouse-docs/tests/test_generate.py`, `test_publishers.py` | Determinism test; gated composed-tree publisher test |
| `README.md` | Step 2 writes one tree; `profile`, `python`, staging |
| `Cargo.lock` | EKOS `b5c9bbe9` |
