---
title: "Runbook — Iceberg maintenance"
order: 81
ekos_generated: true
doc_id: OPS-RB
purpose: "One runbook per pipeline - run time, freshness, retries, idempotency, recovery."
owner: "Platform Engineer"
status: generated
version: 1.90fae1
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Runbook — Iceberg maintenance

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

|  |  |
|---|---|
| Dagster job | `bronze_maintenance_job` |
| Schedule | `0 3 * * *` |
| What it does | compact files, expire snapshots and remove orphan files of every bronze table |
| Expected run time | not measured: this job writes no run report |
| Freshness target | — |
| Retry policy | none in the orchestrator: a failed asset is retried by the next scheduled run |
| Idempotency | every step is safe to repeat |

## Alert recipients

<!-- ekos:manual id="runbook-maintenance-recipients" -->
_Who is paged when this pipeline fails, and the escalation path._
<!-- /ekos:manual -->
