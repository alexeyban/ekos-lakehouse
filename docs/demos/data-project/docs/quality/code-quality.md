---
title: "Code quality"
order: 63
ekos_generated: true
doc_id: DQ-RULES
purpose: "Every rule with id, dimension, threshold, severity, kind and last result."
owner: "Data Steward"
status: generated
version: 2.3ef104
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Code quality

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

`lakehouse check --lint` measures the generated project: lineage completeness (the dbt project compiled back into the EKOS ledger), test and documentation coverage, drift from generated code and `sqlfluff` lint.

Passed: ✅ (all 7 rows).

| Metric | Measured | Method |
|---|---|---|
| lineage | 110/110 | each silver column's column_lineage in the ledger (EKOS dbt analyzer) equals its bronze column; masked columns excluded as computed |
| test_coverage.keys | 16/16 | models with a key that test it unique, from the model YAML in dbt/models/silver/ |
| test_coverage.not_null | 78/78 | NOT NULL and key columns with a not_null test, from the model YAML in dbt/models/silver/ |
| test_coverage.relationships | 19/19 | single-column foreign keys to planned tables with a relationships test, from the model YAML in dbt/models/silver/ |
| documentation | 0/110 | models and columns with a description, from the model YAML in dbt/models/silver/ |
| drift | 99/99 | each generated file against the manifest of what generate wrote (edits) and against what the deployed plan generates now (staleness) |
| lint | 23/23 | sqlfluff lint with the generated .sqlfluff (dialect trino, core rules) |
