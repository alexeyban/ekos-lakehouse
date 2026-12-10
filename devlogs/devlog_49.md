# Devlog 49 — The target's data models (EKOS RFC 0293)

**Date:** 2026-12-10
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

lakehouse-docs writes the target side of EKOS RFC 0293: a conceptual, logical and physical model, the gold
dimensional model, the history strategy, naming conventions, and a data dictionary with logical types, allowed values
and each column's transformation. With the source side in EKOS (devlog_392), all eleven RFC 0293 artifacts are
generated when iDempiere is composed with the Pagila fixture, and every diagram renders.

---

## What was built

| Page | Content |
|---|---|
| `target/conceptual-model.md` | One entity per silver model, related where a `relationships` test checks a key; marts with the models they read |
| `target/logical-model.md` | Silver and gold `erDiagram`s with logical types, PK/FK, cardinality (`not_null` test → mandatory); `_ekos_*` stated once |
| `target/physical-model.md` | Bronze tables (source, columns, key, load), silver and gold models (relation, materialization, engine, key, types, tests); partitioning stated as not declared |
| `target/gold/dimensional-model.md` | fact = measures + keys to ≥ 2 gold models, dimension = referenced by gold models, else other, with the reason; `kind: fact|dimension` in a mart's front matter overrides |
| `target/history-strategy.md` | Bronze per table (mode, watermark, tombstones); silver/gold: snapshot / SCD2 (strategy, key, `dbt_valid_from/to`), incremental, or rebuilt |
| `architecture/naming-conventions.md` | The generators' conventions, then every object that breaks one |
| `governance/data-dictionary.md` | + logical type, allowed values, transformation chain |

Code: `lakehouse_docs/models.py` (`Target`, one function per page), `Mart.kind`, `models.py` added to the binary's
`GENERATOR` (the guard test caught it missing).

## Implementation details worth remembering

- **Typing.** A key is an *identifier* only when it is a single-column primary key or a referencing column. A
  composite grain's columns (`month`) keep their own type. A gold column with no `data_type` takes its single
  source column's type through lineage. Its sources' names also count for amount/quantity, so `revenue` =
  `sum(payment.amount)` is an *amount*.
- **Allowed values** come only from `accepted_values` tests (also nested under `arguments:`) and the source's enum
  labels.

## Knowledge Captured

- lakehouse-docs had 48 ruff findings before this change; this change adds none.

## Files Changed

| File | Change summary |
|---|---|
| `tools/lakehouse-docs/lakehouse_docs/models.py` | New |
| `tools/lakehouse-docs/lakehouse_docs/pages.py` | Calls it; dictionary columns |
| `tools/lakehouse-docs/lakehouse_docs/project.py` | `Mart.kind` |
| `tools/lakehouse-docs/tests/test_generate.py` | Pages, types, history, allowed values, `kind:` override, naming breakers |
| `tools/lakehouse-docs/README.md` | The new pages |
| `crates/lakehouse-ext/src/docs.rs` | `models.py` in `GENERATOR` |
| `Cargo.lock` | EKOS `9f3c8d46` |
