---
title: "Data quality & reconciliation"
order: 60
ekos_generated: true
doc_id: DQ-RULES
purpose: "Every rule with id, dimension, threshold, severity, kind and last result."
owner: "Data Steward"
status: generated
version: 2.dfa40c
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Data quality & reconciliation

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

| Area | Result |  | Notes |
|---|---|---|---|
| [Source ↔ bronze reconciliation](../quality/reconciliation.md) | 16 green, 0 diverged, 0 unverified | ✅ | planted controls missed: 0 |
| [dbt data tests](../quality/data-tests.md) | 116 defined, no run results | — |  |
| [Code quality (lakehouse check)](../quality/code-quality.md) | 7/7 metrics met | ✅ |  |
| [Pipeline health](../quality/health.md) | healthy: 34 | ✅ |  |

Every rule with its id, dimension, threshold and severity: [Data quality rules](../quality/data-quality-rules.md).

## What is checked, and how

| Check | Layer | How |
|---|---|---|
| Reconciliation | source → bronze | row counts, then bucketed canonical checksums (V1–V3), with a planted one-row control that must be detected |
| Key uniqueness / not-null / relationships / accepted values | silver | dbt tests generated from source constraints, each naming its evidence |
| Grain uniqueness, measure reconciliation | gold | dbt tests generated with the mart |
| Lineage, test & doc coverage, drift, lint | code | `lakehouse check --lint` |
| Freshness, failures, unverified runs, schema pending | all | `lakehouse status` from run facts |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="quality-signoff" -->
<!-- UAT / reconciliation sign-off: who verified, when, against which evidence run. -->
<!-- /ekos:manual -->
