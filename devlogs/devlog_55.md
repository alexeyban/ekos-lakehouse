# Devlog 55 — EKOS RFC 0298 in lakehouse-docs: pages people can read

**Date:** 2026-12-12
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

EKOS RFC 0298 (EKOS devlog_398) adds a reader layer to the data-project documentation and fifteen
readability rules. EKOS builds the guide and composes the tree; this repository's half is
lakehouse-docs' pages following the same rules, code labels on the pipeline's tests, and the
publishers. The Pagila demo (`docs/demos/data-project/`) was regenerated: 566 → 58 readability
warnings, 0 → 5 of 5 reader questions answered.

---

## What was built

| Component | Change |
|---|---|
| `lakehouse_docs/md.py` | `table()` drops a column empty in ≥ 90 % of ≥ 3 rows into a sentence and a one-value column (> 5 rows) into a line above; `settle_manual()` moves an unfilled manual section's markers to the end of the page as a comment, a filled one stays in place |
| `project.py` | `Test.labels` (`meta.labels`), `values_text()` and `shown()` for display (`CO` Completed; "label unknown" where none is known); `apply_labels()` from a `--labels` file; `describe()` unchanged — it is the DQ id key |
| `specs.py` / `steps.py` | `collapse_steps()`: six or more steps of one shape (19 Y/N flags) are one line; a transformation's rules grouped by shape; STM layer pages count rows by (expression on its own column, type change) and list the rest; requirements count constraints by kind; code-declared value lists are `CON`, not `BR` (R7); lead sentences on silver and transformation pages |
| `governance.py` | DQ register *Rules by pattern* (check with the column replaced, dimension, severity); expressions with labels; ADRs open with a sentence and keep every section ("Not recorded yet" as a plain default) |
| `models.py` / `pages.py` | naming-convention breakers grouped; data contracts state the form once and list each table in one row |
| `publish/` | `guide/index.md` first in every wiki; Confluence's expand macro for `<details>` |
| `crates/bronze`, `crates/silver` | `CodeFacts.labels` from the ledger's application model; written as `meta.labels` on code-list `accepted_values` tests |
| `crates/lakehouse-ext` | `lakehouse docs generate` writes the ledger's labels to a file and passes `--labels`; runs the check with readability; `lakehouse docs check --readability [--strict] [--reader-eval FILE]` |

## Decisions
- Labels reach lakehouse-docs two ways: the test's `meta.labels` (pipelines planned from now on) and a
  labels file written from the ledger at docs time (pipelines planned before — re-planning iDempiere
  would need the Oracle database).
- Pattern grouping replaces per-row listings only on pages that are registers or mappings; each
  model's own page keeps every column and test, and the twin keeps every row.

## Knowledge Captured
- `Test.describe()` feeds `test:<model>:<column>:<describe>` keys in `ids.json`: a display change
  there would renumber every DQ rule.
- Silver STM rows read `bronze."<col>"`, not the word "pass-through"; group by the expression with
  the row's own column replaced.
- A DQ shape regex that masks upper-case words also eats `NOT NULL`; mask only tokens with an
  underscore.
- `lakehouse docs generate` needs a Python 3.11+ with PyYAML and sqlglot (set `python` in
  `[extensions.lakehouse.docs]`); without it the documentation silently covers the source only (a
  warning on stderr) — the demo regeneration used a scratch virtualenv first on PATH.

## Files Changed
| File | Change summary |
|---|---|
| `tools/lakehouse-docs/lakehouse_docs/{md,project,specs,steps,governance,models,pages,generate,__main__}.py` | the rules above |
| `tools/lakehouse-docs/publish/{wiki_common,publish_confluence}.py` | guide first, expand macro |
| `tools/lakehouse-docs/tests/*` | `test_readable.py`; assertions moved to banners, sentences and patterns |
| `crates/bronze/src/model.rs`, `crates/silver/src/lib.rs`, `crates/lakehouse-ext/src/{facts,docs,lib}.rs`, `crates/gold/src/tests.rs` | labels, check options |
| `docs/demos/data-project/` | regenerated docs, transcript 22, reader eval, README |
| `Cargo.lock` | EKOS RFC 0298 |
