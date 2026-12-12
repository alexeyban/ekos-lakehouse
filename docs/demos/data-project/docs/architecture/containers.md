---
title: "Containers (C4 level 2)"
order: 27
ekos_generated: true
doc_id: SA-C4-2
purpose: "The deployed services with technology, version and purpose."
owner: "Solution Architect"
status: generated
version: 1.54e91c
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Containers (C4 level 2)

C4 level 2: the containers of the declared deployment, each with its technology, version and purpose.

```mermaid
C4Container
  title Containers: Pagila rentals lakehouse (EKOS demo)
  System_Boundary(b____deploy_docker_compose_lakehouse_yml, "../deploy/docker-compose.lakehouse.yml") {
    Container(___deploy_docker_compose_lakehouse_yml_lh_bucket, "lh-bucket", "AWS CLI 2.36.44", "one-shot set-up job")
    Container(___deploy_docker_compose_lakehouse_yml_lh_dagster, "lh-dagster", "Dagster 1.13.26", "orchestrator: schedules bronze loads · dbt builds and maintenance")
    Container(___deploy_docker_compose_lakehouse_yml_lh_otel, "lh-otel", "OpenTelemetry Collector 0.161.0", "receives health metrics")
    Container(___deploy_docker_compose_lakehouse_yml_lh_polaris, "lh-polaris", "Apache Polaris 1.8.0", "Iceberg REST catalog")
    Container(___deploy_docker_compose_lakehouse_yml_lh_polaris_setup, "lh-polaris-setup", "curl 8.22.0", "one-shot set-up job")
    ContainerDb(___deploy_docker_compose_lakehouse_yml_lh_postgres, "lh-postgres", "PostgreSQL with pgvector 0.8.7-pg18-trixie", "relational database")
    ContainerDb(___deploy_docker_compose_lakehouse_yml_lh_seaweedfs, "lh-seaweedfs", "SeaweedFS 4.48", "S3 object storage for Iceberg data and metadata")
    Container(___deploy_docker_compose_lakehouse_yml_lh_trino, "lh-trino", "Trino 483", "query engine: moves source rows into Iceberg · runs the dbt SQL")
  }
  Rel(___deploy_docker_compose_lakehouse_yml_lh_bucket, ___deploy_docker_compose_lakehouse_yml_lh_seaweedfs, "uses")
  Rel(___deploy_docker_compose_lakehouse_yml_lh_polaris, ___deploy_docker_compose_lakehouse_yml_lh_bucket, "uses")
  Rel(___deploy_docker_compose_lakehouse_yml_lh_polaris_setup, ___deploy_docker_compose_lakehouse_yml_lh_polaris, "uses")
  Rel(___deploy_docker_compose_lakehouse_yml_lh_trino, ___deploy_docker_compose_lakehouse_yml_lh_polaris_setup, "uses")
  Rel(___deploy_docker_compose_lakehouse_yml_lh_trino, ___deploy_docker_compose_lakehouse_yml_lh_postgres, "uses")
```

| Container | File | Technology | Version | Purpose | Depends on |
|---|---|---|---|---|---|
| `lh-bucket` | `../deploy/docker-compose.lakehouse.yml` | AWS CLI | `2.36.44` | one-shot set-up job | `lh-seaweedfs` |
| `lh-dagster` | `../deploy/docker-compose.lakehouse.yml` | Dagster | `1.13.26` | orchestrator: schedules bronze loads, dbt builds and maintenance | — |
| `lh-otel` | `../deploy/docker-compose.lakehouse.yml` | OpenTelemetry Collector | `0.161.0` | receives health metrics | — |
| `lh-polaris` | `../deploy/docker-compose.lakehouse.yml` | Apache Polaris | `1.8.0` | Iceberg REST catalog | `lh-bucket` |
| `lh-polaris-setup` | `../deploy/docker-compose.lakehouse.yml` | curl | `8.22.0` | one-shot set-up job | `lh-polaris` |
| `lh-postgres` | `../deploy/docker-compose.lakehouse.yml` | PostgreSQL with pgvector | `0.8.7-pg18-trixie` | relational database | — |
| `lh-seaweedfs` | `../deploy/docker-compose.lakehouse.yml` | SeaweedFS | `4.48` | S3 object storage for Iceberg data and metadata | — |
| `lh-trino` | `../deploy/docker-compose.lakehouse.yml` | Trino | `483` | query engine: moves source rows into Iceberg, runs the dbt SQL | `lh-polaris-setup`, `lh-postgres` |
