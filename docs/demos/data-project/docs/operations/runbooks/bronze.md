---
title: "Runbook — Load and build"
order: 81
ekos_generated: true
doc_id: OPS-RB
purpose: "One runbook per pipeline - run time, freshness, retries, idempotency, recovery."
owner: "Platform Engineer"
status: generated
version: 2.f38276
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Runbook — Load and build

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

|  |  |
|---|---|
| Dagster job | `bronze` |
| Schedule | `0 * * * *` |
| What it does | sync source changes, load 16 bronze tables, reconcile, `dbt build` (silver, snapshots, gold), health |
| Expected run time | median 58.8 s, p95 59.2 s over 2 runs |
| Freshness target | — |
| Retry policy | none in the orchestrator: a failed asset is retried by the next scheduled run |
| Idempotency | 14 full-load tables replaced, so a rerun gives the same copy; 2 incremental tables appended from the watermark; silver keeps the latest row per key, so a rerun changes no silver row |

## Recovery, by health state

| State | First action |
|---|---|
| late | check Dagster for a stuck or failed run; `ekos-lakehouse lakehouse doctor` |
| failing | read the cause in `lakehouse status`; failing silver tests link to the source change or data finding |
| unverified | rerun `lakehouse reconcile --table …`; do not trust the table until green |
| schema_pending | review the branch `ekos/change/<table>/<id>`; merging is the approval |
| diverged (reconciliation) | check the watermark; `lakehouse reload --table …` if it missed updates |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="runbook-bronze-recipients" -->
<!-- Who is paged when this pipeline fails, and the escalation path. -->
<!-- /ekos:manual -->
