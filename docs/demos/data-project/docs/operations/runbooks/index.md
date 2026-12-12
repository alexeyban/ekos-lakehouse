---
title: "Runbooks"
order: 80
ekos_generated: true
doc_id: OPS-RB
purpose: "One runbook per pipeline - run time, freshness, retries, idempotency, recovery."
owner: "Platform Engineer"
status: generated
version: 2.dc67a2
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Runbooks

One runbook per pipeline. Everyday commands and what to do per health state are below.

| Pipeline | Dagster job | Schedule | Run time |
|---|---|---|---|
| [Load and build](../../operations/runbooks/bronze.md) | `bronze` | `0 * * * *` | median 58.8 s, p95 59.2 s over 2 runs |
| [Iceberg maintenance](../../operations/runbooks/maintenance.md) | `bronze_maintenance_job` | `0 3 * * *` | not measured: this job writes no run report |

## Everyday commands

```bash
ekos-lakehouse lakehouse doctor            # which services answer
ekos-lakehouse lakehouse status            # health per table and layer
ekos-lakehouse lakehouse runs              # every recorded run
ekos-lakehouse lakehouse reconcile         # V1–V3 with a planted control
ekos-lakehouse lakehouse check --lint      # lineage, coverage, drift, lint
ekos-lakehouse lakehouse sync              # apply safe source changes, propose the rest
ekos-lakehouse lakehouse proposals         # what waits for a merge
ekos-lakehouse lakehouse reload --table <schema.table>   # full reload on the next run
```

Schedules: bronze `0 * * * *`, maintenance `0 3 * * *`.

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="runbook-contacts" -->
<!-- On-call rotation, escalation path, source-system DBA contact. -->
<!-- /ekos:manual -->
<!-- ekos:manual id="runbook-known-issues" -->
<!-- Recurring incidents and their fixes. -->
<!-- /ekos:manual -->
