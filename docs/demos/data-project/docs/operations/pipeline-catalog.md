---
title: "Pipeline catalog"
order: 85
ekos_generated: true
doc_id: PR-CAT
purpose: "Every job with schedule, inputs, outputs, owner, freshness SLA and recorded runs."
owner: "Data Engineer"
status: generated
version: 1.3f67d3
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Pipeline catalog

Every job the pipeline runs: what triggers it, what it reads and writes, who owns it, its freshness target and its recorded runs. What to do when one fails is in the [runbooks](../operations/runbooks/index.md); how bad records are treated is on [error handling](../operations/error-handling.md).

| Job | Kind | Schedule | Inputs | Outputs | Owner | Freshness SLA | Last run | Recorded time |
|---|---|---|---|---|---|---|---|---|
| bronze loads | Dagster assets (group `bronze`) in job `bronze` | `0 * * * *` | 16 source table(s) in `pagila` | 16 bronze table(s) | _not stated (`owners` in lakehouse-docs.toml)_ | — | ✅ healthy 16 | median 0.2s per table (16 tables, last run) |
| silver models | dbt selection `models/silver`, `dbt build` in job `bronze` | `0 * * * *` | bronze tables | 16 model(s) | _not stated (`owners` in lakehouse-docs.toml)_ | — | — | — |
| gold marts | dbt selection `models/gold`, `dbt build` in job `bronze` | `0 * * * *` | silver models | 2 model(s) | _not stated (`owners` in lakehouse-docs.toml)_ | — | — | — |
| health | Dagster asset `lakehouse/health` in job `bronze` | `0 * * * *` | every load and build | alerts, metrics, health states | _not stated (`owners` in lakehouse-docs.toml)_ | — | — | — |
| Iceberg maintenance | Dagster job `bronze_maintenance_job` | `0 3 * * *` | bronze tables | compacted files, expired snapshots | _not stated (`owners` in lakehouse-docs.toml)_ | — | — | — |

## Jobs by layer

```mermaid
flowchart LR
  cron1(("0 * * * *"))
  cron2(("0 3 * * *"))
  subgraph job_bronze["job: bronze"]
    bronze["bronze loads<br/>16 tables"]
    silver["silver<br/>16 models"]
    gold["gold<br/>2 marts"]
    health["health"]
  end
  cron1 --> bronze
  bronze --> silver
  silver --> gold
  gold --> health
  maint["job: bronze_maintenance_job<br/>Iceberg maintenance"]
  cron2 --> maint
```
