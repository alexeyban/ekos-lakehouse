# Devlog 50 — Processing documentation: STM, transformation specs, rules and requirements (EKOS RFC 0294)

**Date:** 2026-12-11
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

lakehouse-docs writes EKOS RFC 0294's processing documentation:
- a source-to-target mapping per layer pair;
- one transformation specification per model and snapshot, with logic steps rendered from the SQL;
- lineage at system level, business rules, requirements and implemented constraints;
- a pipeline catalog and an error-handling page;
- stable `TR` / `BR` / `REQ` / `CON` ids.

On the Pagila fixture:
- every gold column has a complete mapping row;
- 0 of 10 specifications are partial;
- with no requirements file, the requirements page shows only `CON` rows.

Composed with iDempiere in EKOS, all seven artifacts are *generated* (EKOS devlog_393).

---

## EKOS RFC 0294 — processing documentation

### Problem / motivation
`lineage/column-lineage.md` gave source → target with the transform chain only: no type conversion, default, null
handling or rule references. The logic of a model was only its SQL. There was no catalog of jobs, no system-level
lineage and no ids anything could cite.

### What was built
| Component | Change |
|---|---|
| `lakehouse_docs/ids.py` (new) | `Ids`: load / `reserve` (sorted, after the highest number) / `claim` (a number a person wrote) / `get` / `save` only when changed; file `<out>/_ekos/ids.json` |
| `lakehouse_docs/steps.py` (new) | `describe(sql, dialect) → Logic`: numbered steps and types from sqlglot's AST by template; an unknown node is shown as SQL and makes the spec partial |
| `lakehouse_docs/specs.py` (new) | `Processing` collects CON (from tests, load modes, snapshots, mart grain), BR (mart terms and filters, glossary terms marts use, code claims, described tests), REQ (file / toml / mart `implements`), specs. Pages: STM summary + `lineage/stm/*.md`, `target/transformations/`, `business/business-rules.md`, `business/requirements.md`, `operations/pipeline-catalog.md`, `operations/error-handling.md`; `system_lineage()` |
| `pages.py` | lineage page has system / dataset / column levels; the old column-lineage builder is gone (the page now points to the mapping); home and operations link the new pages; `Site.ids`, `Site.warnings` |
| `generate.py` | loads and saves the ids; requirement warnings reach the run's warnings |
| `project.py` | `Test.severity` / `Test.description`, `Snapshot.updated_at` / `check_cols`, `Mart.implements` |
| `config.py` | `requirements`, `requirements-file` |
| `lineage.py` | a quoted `var('x')` reads as `'var:x'` in expressions (was `'jinja'`) |
| `publish/wiki_common.py` | the Mermaid counter is unbounded (it stopped at 10,000 diagrams per page) |
| `crates/lakehouse-ext/src/docs.rs` | `ids.py`, `specs.py`, `steps.py` compiled into the binary |
| `tests/test_processing.py` (new) | 13 tests: pages, complete gold rows, type/mask/null columns, a spec per model with ≤10 % partial, CON-only without requirements, REQ cited by the STM, rule sources, id stability and non-reuse, written-id clash, step templates, catalog, error handling, system lineage |
| `tests/test_publishers.py` | `_ls` uses `ls-tree -z` |

### Implementation details worth remembering
- sqlglot 30 renames `from` / `with` to `from_` / `with_` in `Select.args`; `steps._arg` reads either, because
  `requirements.txt` allows sqlglot ≥ 25.
- The generated silver dedup (`row_number() over (partition by k order by _ekos_loaded_at desc) as _ekos_rn` in a CTE,
  `_ekos_rn = 1` later) is recognised across CTEs: the projection records the rank column, the filter turns it into
  "keep the latest row per k".
- A masked column is either a hash (any `hmac`/`sha`/`md5`/`hash` function in the expression) or `NULL` /
  `CAST(NULL AS …)`.
- Group-by ordinals (`group by 1, 2, 3`) are named after the select list's output names.
- Tests' `severity` and `description` used to land in `Test.args`; they are fields now and kept out of `args`.

### Decisions
- One STM page per layer pair rather than one page: iDempiere-size pipelines have thousands of target columns.
- A pass-through column with a not-null test reads "NULL fails the `not_null` test"; no other null behaviour is
  claimed unless the SQL shows it.
- The catalog states only the jobs the generated Dagster code defines. "Recorded time" says which run it comes from;
  there is no median over runs, because the collected evidence holds one run.
- No reject or quarantine table exists in generated pipelines, and the error-handling page says so instead of
  leaving a slot.

---

## Knowledge Captured
- `git ls-tree --name-only` quotes non-ASCII names unless `-z` (or `core.quotePath=false`) is given. A count by
  name prefix silently misses them.
- The curated `SequenceDiagrams.md` in a composed iDempiere tree holds 33,576 diagrams (13.6 MB). The Azure DevOps
  and Confluence publishers raised `StopIteration` on it. They now take it, but the composed-tree publisher test
  then takes 14 min 46 s against 46 s without that one page. The page itself is an EKOS follow-up.

---

## Files Changed
| File | Change summary |
|---|---|
| `tools/lakehouse-docs/lakehouse_docs/{ids,steps,specs}.py` | new |
| `tools/lakehouse-docs/lakehouse_docs/{pages,generate,project,config,lineage}.py` | wiring, fields, var placeholder |
| `tools/lakehouse-docs/publish/wiki_common.py` | unbounded Mermaid counter |
| `tools/lakehouse-docs/tests/test_processing.py` | new |
| `tools/lakehouse-docs/tests/test_publishers.py` | `ls-tree -z` |
| `tools/lakehouse-docs/README.md` | pages, requirements file, ids file |
| `crates/lakehouse-ext/src/docs.rs` | three modules compiled in |
