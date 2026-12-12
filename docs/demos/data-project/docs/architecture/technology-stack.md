---
title: "Technology stack"
order: 31
ekos_generated: true
doc_id: SA-STACK
purpose: "Every technology in use with its version."
owner: "Solution Architect"
status: generated
version: 1.618965
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Technology stack

Every technology the product runs on, with the version the deployment pins. A version nothing pins is said to be so.

| Technology | Version | Role | Where the version comes from |
|---|---|---|---|
| AWS CLI | `2.36.44` | one-shot set-up job | `../deploy/docker-compose.lakehouse.yml` |
| Dagster | `1.13.26` | orchestrator: schedules bronze loads, dbt builds and maintenance | `../deploy/docker-compose.lakehouse.yml` |
| OpenTelemetry Collector | `0.161.0` | receives health metrics | `../deploy/docker-compose.lakehouse.yml` |
| Apache Polaris | `1.8.0` | Iceberg REST catalog | `../deploy/docker-compose.lakehouse.yml` |
| curl | `8.22.0` | one-shot set-up job | `../deploy/docker-compose.lakehouse.yml` |
| PostgreSQL with pgvector | `0.8.7-pg18-trixie` | relational database | `../deploy/docker-compose.lakehouse.yml` |
| SeaweedFS | `4.48` | S3 object storage for Iceberg data and metadata | `../deploy/docker-compose.lakehouse.yml` |
| Trino | `483` | query engine: moves source rows into Iceberg, runs the dbt SQL | `../deploy/docker-compose.lakehouse.yml` |
| dbt | `1.12.7` | transforms (adapter `dbt-trino`) | `dbt/` (dbt's `manifest.json`) |
| Apache Iceberg | — | table format of every layer (Parquet files) | lock: `target-catalog` |
