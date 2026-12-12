---
title: "Deployment"
order: 29
ekos_generated: true
doc_id: SA-DEPL
purpose: "Where each container runs and how it is deployed."
owner: "Solution Architect"
status: generated
version: 1.35c0fd
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Deployment

Where the containers run, from the declared deployment files. Environment variables are listed by name only.

Files read: `../deploy/docker-compose.lakehouse.yml`.

| Service | File | Image | Ports | Network | Volumes | Memory limit | Environment (names) |
|---|---|---|---|---|---|---|---|
| `lh-bucket` | `../deploy/docker-compose.lakehouse.yml` | `amazon/aws-cli:2.36.44` | — | default | 0 | — | `AWS_ACCESS_KEY_ID`, `AWS_ENDPOINT_URL`, `AWS_REGION`, `AWS_SECRET_ACCESS_KEY` |
| `lh-dagster` | `../deploy/docker-compose.lakehouse.yml` | `ekos-lakehouse/dagster:1.13.26` | — | host | 2 | 1g | `DAGSTER_HOME`, `EKOS_LAKEHOUSE_BIN`, `EKOS_LH_PG_PASSWORD`, `EKOS_LH_PII_KEY`, `EKOS_LH_PROJECT`, `EKOS_LH_TRINO_URL`, `HOME` |
| `lh-otel` | `../deploy/docker-compose.lakehouse.yml` | `otel/opentelemetry-collector-contrib:0.161.0` | `127.0.0.1:54318:4318`, `127.0.0.1:58889:8889` | default | 1 | 256m | — |
| `lh-polaris` | `../deploy/docker-compose.lakehouse.yml` | `apache/polaris:1.8.0` | `127.0.0.1:58181:8181`, `127.0.0.1:58182:8182` | default | 0 | 1g | `AWS_ACCESS_KEY_ID`, `AWS_REGION`, `AWS_SECRET_ACCESS_KEY`, `POLARIS_BOOTSTRAP_CREDENTIALS`, `polaris.realm-context.realms`, `quarkus.otel.sdk.disabled` |
| `lh-polaris-setup` | `../deploy/docker-compose.lakehouse.yml` | `alpine/curl:8.22.0` | — | default | 1 | — | `CLIENT_ID`, `CLIENT_SECRET` |
| `lh-postgres` | `../deploy/docker-compose.lakehouse.yml` | `pgvector/pgvector:0.8.7-pg18-trixie` | `127.0.0.1:55433:5432` | default | 1 | 512m | `LANG`, `POSTGRES_DB`, `POSTGRES_PASSWORD`, `POSTGRES_USER`, `TZ` |
| `lh-seaweedfs` | `../deploy/docker-compose.lakehouse.yml` | `chrislusf/seaweedfs:4.48` | `127.0.0.1:58333:8333` | default | 2 | 1g | — |
| `lh-trino` | `../deploy/docker-compose.lakehouse.yml` | `trinodb/trino:483` | `127.0.0.1:58080:8080` | default | 1 | 2g | `AWS_ACCESS_KEY_ID`, `AWS_REGION`, `AWS_SECRET_ACCESS_KEY`, `CLIENT_ID`, `CLIENT_SECRET`, `ORA_PASSWORD`, `PG_PASSWORD` |

**Named volumes:** `lh-pg-data` (../deploy/docker-compose.lakehouse.yml), `lh-s3-data` (../deploy/docker-compose.lakehouse.yml)

## Environments

<!-- ekos:manual id="deployment-topology" -->
_Production topology: hosts or cloud services, network zones, scaling, who can deploy._
<!-- /ekos:manual -->
