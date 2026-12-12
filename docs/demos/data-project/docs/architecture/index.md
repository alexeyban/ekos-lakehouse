---
title: "Architecture description"
order: 20
ekos_generated: true
doc_id: SA-C4-3
purpose: "The components of the platform and the application code, and their responsibilities."
owner: "Solution Architect"
status: generated
version: 2.27badf
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Architecture description

## Context

```mermaid
flowchart LR
  SRC[("PostgreSQL 18 (Pagila sample database)<br/>source OLTP")]
  subgraph DP["Data plane"]
    TRINO["Trino<br/>postgresql + iceberg connectors"]
    POL["Polaris<br/>Iceberg REST catalog"]
    S3[("S3 object storage<br/>Iceberg data + metadata")]
    DAG["Dagster<br/>schedules bronze SQL + dbt-trino"]
  end
  subgraph CP["Control plane"]
    EKOS["EKOS + Lakehouse extension<br/>plan · generate · reconcile · check · sync"]
    GIT[("Pipeline Git repository<br/>SQL · dbt · Dagster · proposals")]
    LEDGER[("EKOS ledger<br/>facts with evidence")]
  end
  USERS["Consumers<br/>BI · analysts · agents (MCP read-only)"]
  SRC -- reads catalog --> EKOS
  EKOS -- commits / proposals --> GIT
  GIT -- code --> DAG
  DAG -- runs --> TRINO
  SRC -- rows --> TRINO
  TRINO --> POL
  POL --> S3
  DAG -- run-report --> EKOS
  EKOS --> LEDGER
  TRINO -- gold marts --> USERS
```
EKOS is in the control plane only: it reads the source catalog, generates pipeline code into Git and records every run and check as facts. Trino moves the rows, Dagster schedules runs, and people approve what is lossy, breaking or business-facing (merge = approval).

## Components

| Component | Role | Endpoint / setting |
|---|---|---|
| Source | PostgreSQL 18 (Pagila sample database) | `127.0.0.1:55433/pagila` |
| Trino | query engine; moves source rows into Iceberg | `http://127.0.0.1:58080` |
| Polaris | Iceberg REST catalog | `http://127.0.0.1:58182/q/health` |
| Object storage | Iceberg data and metadata files | `http://127.0.0.1:58333` |
| Dagster | orchestrator; bronze assets, dbt assets, maintenance |  |
| dbt-trino | silver and gold transforms with tests | `dbt/` in the pipeline repo |
| EKOS ledger | facts: plan, runs, reconciliations, checks, changes | project `.ekos/` |

## Layers

| Layer | Location | Built by | Contract |
|---|---|---|---|
| Bronze | `iceberg` · namespace `bronze_<schema>` | generated Trino SQL, one asset per table | faithful copy; append-only with `_ekos_*` columns; reconciled to source every run |
| Silver | schema `silver_<schema>` (`silver_<tag><schema>` for a project with its own namespace prefix), model `<schema>__<table>` | generated dbt-trino, no model in the loop | latest row per key, deletes removed, approved PII masked; key/not-null/FK/enum tests |
| Gold | schema `gold`, model `gold__<mart>` | drafted from a written description, approved by merge | every term resolved; grain uniqueness and measure reconciliation tests |

## Load strategy

| Mode | Tables | Meaning |
|---|---|---|
| full | 14 | `CREATE OR REPLACE TABLE … AS SELECT` each run, one atomic commit |
| incremental | 2 | rows at or after the highest loaded watermark; key-set diff appends delete tombstones |

Bronze schedule: `0 * * * *` · Iceberg maintenance: `0 3 * * *`. Per-table choices and their evidence are in [Bronze](../target/bronze.md).

## One pipeline run

```mermaid
sequenceDiagram
  autonumber
  participant D as Dagster
  participant T as Trino
  participant I as Iceberg (Polaris + S3)
  participant E as EKOS
  participant G as Git
  D->>E: lakehouse sync (source changes)
  E->>G: commit safe changes / open proposals
  D->>T: bronze SQL per table (full or incremental)
  T->>I: write snapshot
  D->>E: run-report (rows, snapshot id, status)
  D->>E: lakehouse reconcile (V1–V3 + planted control)
  D->>T: dbt build (silver, gold, tests)
  D->>E: run-report --dbt-results
  E-->>D: status / alert transitions
```

## Source schema changes

Detected at the start of every run by comparing the live catalog with the deployed plan. Safe classes (new table, new nullable column, safe widening) are committed automatically; breaking classes (rename, drop, narrowing, new NOT NULL, key change) become a branch `ekos/change/<table>/<id>` with impact attached. See [Schema changes](../operations/schema-changes.md).

## Solution architecture

| Page | Covers |
|---|---|
| [Logical data flow](../architecture/data-flow.md) | the stages without product names |
| [Integration patterns](../architecture/integration-patterns.md) | full, incremental, deletes, history, files |
| [Data lifecycle](../architecture/data-lifecycle.md) | retention, history and deletion per layer |
| [Consumers](../architecture/consumers.md) | who reads which mart |
| [System context (C4 1)](../architecture/system-context.md) | people and systems around the product |
| [Containers (C4 2)](../architecture/containers.md) | the declared deployment's services with versions |
| [Components (C4 3)](../architecture/components.md) | the pipeline repository and the commands acting on it |
| [Deployment](../architecture/deployment.md) | where the containers run |
| [Security](../architecture/security.md) | access, secrets, masking, agents |
| [Technology stack](../architecture/technology-stack.md) | versions and where they come from |
| [Non-functional requirements](../architecture/nfr.md) | targets and measured values |
| [Capacity](../architecture/capacity.md) | rows and growth per table |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="architecture-environments" -->
<!-- Dev / test / prod: where each runs, how code is promoted, who can deploy. -->
<!-- /ekos:manual -->
<!-- ekos:manual id="architecture-notes" -->
<!-- Integration points, network zones, capacity, cost and anything a new engineer must know. -->
<!-- /ekos:manual -->
