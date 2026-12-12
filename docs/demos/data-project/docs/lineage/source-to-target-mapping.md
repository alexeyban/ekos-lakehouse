---
title: "Source-to-target mapping"
order: 51
ekos_generated: true
doc_id: PR-STM
purpose: "One row per target column - source, expression, type conversion, defaults, null handling, rules."
owner: "Data Engineer"
status: generated
version: 1.8a53e3
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Source-to-target mapping

One row per target column: where it comes from, the expression, the type conversion, the default, how NULLs are handled, the data-quality tests on it and the rules it carries (`REQ` stated requirements, `BR` business rules, `CON` implemented constraints). A row is **complete** when its source is resolved from the SQL (not matched by name) and its target type is known.

| Layer pair | Columns | Complete | Incomplete |
|---|---|---|---|
| [Source → bronze](../lineage/stm/source-to-bronze.md) | 94 | 94 | 0 |
| [Bronze → silver](../lineage/stm/bronze-to-silver.md) | 94 | 94 | 0 |
| [Silver → gold](../lineage/stm/silver-to-gold.md) | 8 | 8 | 0 |
| [Gold back to source](../lineage/stm/gold-to-source.md) | 8 | 8 | 0 |

Each model's page also lists its columns' sources and transforms; the gold mart pages draw them.
