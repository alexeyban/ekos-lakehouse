---
title: "final — data documentation"
order: 0
ekos_generated: true
doc_id: HOME
purpose: "What this documentation covers, the numbers at a glance and where everything is."
owner: "Data Architect"
status: generated
version: 1.6da14e
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# final — data documentation

Documentation of **final**, composed by EKOS from its knowledge ledger and the generators' own output. Edit only inside the sections marked for notes: regeneration keeps them and replaces everything else.

<!-- ekos:manual id="home.purpose" -->
Monthly rentals and revenue per customer for the retention and finance teams, built from the Pagila rental database. *(Written by hand: this section is kept when the pages are regenerated.)*
<!-- /ekos:manual -->

**Must: 20 of 20 generated** — see [Documentation coverage](coverage.md).

## Contents

### Business

- [Business overview](business/index.md) — generated
- [Glossary](business/glossary.md) — generated
- [Business rules](business/business-rules.md) — generated
- [Requirements and implemented constraints](business/requirements.md) — generated

### Architecture

- [Logical data flow](architecture/data-flow.md) — generated
- [Integration patterns](architecture/integration-patterns.md) — generated
- [Data lifecycle](architecture/data-lifecycle.md) — generated
- [Consumers](architecture/consumers.md) — generated
- [System context (C4 level 1)](architecture/system-context.md) — generated
- [Containers (C4 level 2)](architecture/containers.md) — generated
- [Components (C4 level 3)](architecture/components.md) — generated
- [Deployment](architecture/deployment.md) — generated
- [Security architecture](architecture/security.md) — generated
- [Technology stack](architecture/technology-stack.md) — generated
- [Non-functional requirements](architecture/nfr.md) — generated
- [Capacity](architecture/capacity.md) — generated
- [Naming conventions](architecture/naming-conventions.md) — generated
- [Architecture decision records](architecture/decisions/index.md) — generated
- [Risk register](architecture/decisions/risks.md) — generated
- [Technical debt register](architecture/decisions/tech-debt.md) — generated

### Source

- [Source systems inventory](source/systems.md) — generated
- [Source conceptual data model](source/conceptual-model.md) — generated
- [Source logical data model](source/logical-model.md) — generated
- [Source physical data model](source/physical-model.md) — generated
- [Source data dictionary](source/data-dictionary.md) — generated
- [Source logic](source/logic/index.md) — generated
- [Document lifecycles](source/lifecycles/index.md) — generated
- [Source schema history](source/history/index.md) — generated
- [Source findings](source/findings/index.md) — generated

### Target

- [Target conceptual data model](target/conceptual-model.md) — generated
- [Target logical data model](target/logical-model.md) — generated
- [Dimensional model](target/gold/dimensional-model.md) — generated
- [History strategy](target/history-strategy.md) — generated
- [Transformation specifications](target/transformations/index.md) — generated
- [Target physical data model](target/physical-model.md) — generated

### Lineage

- [Source-to-target mapping](lineage/source-to-target-mapping.md) — generated
- [Lineage](lineage/index.md) — generated

### Data quality

- [Data quality rules](quality/data-quality-rules.md) — generated

### Governance

- [Target data dictionary](governance/data-dictionary.md) — generated
- [PII and masking](governance/pii-and-security.md) — generated
- [Data classification](governance/data-classification.md) — generated
- [Data ownership](governance/data-ownership.md) — generated
- [Metadata management](governance/metadata.md) — generated

### Operations

- [Pipeline catalog](operations/pipeline-catalog.md) — generated
- [Error handling](operations/error-handling.md) — generated
- [Monitoring](operations/monitoring.md) — generated
- [Runbooks](operations/runbooks/index.md) — generated
- [Backup and recovery](operations/backup-recovery.md) — generated
- [CI/CD](operations/ci-cd.md) — generated
- [Changes](operations/schema-changes.md) — generated
- [Operations overview](operations/index.md) — generated

## At a glance

### Source estate (final)

|  | count |
|---|---|
| tables | 71 |
| tables in scope | 71 |
| functional areas | 3 |
| business entities (conceptual model) | 71 |
| foreign keys | 37 |
| application-model tables | 0 |
| document types with a lifecycle | 0 |
| routines | 9 |
| glossary terms | 0 |
| migration scripts | 0 |
| open conflicts | 0 |
| Talend jobs | 0 |

### Data product (Pagila rentals lakehouse (EKOS demo) — data documentation)

|  | Value |
|---|---|
| Source tables (planned / refused) | 16 / 0 |
| Source columns | 94 |
| Silver models | 16 |
| Gold marts | 2 |
| Other dbt models (e.g. Pentaho translations) | 0 |
| Generated dbt tests | 116 |
| Reconciliation (green / diverged / unverified) | 16 / 0 / 0 |
| Health states | healthy: 34 |
| Proposals in the repository | 2 |

## Provenance

- ledger committed: 2026-12-12T06:14:56Z
- ledger commit: 913d3335960f
- profile: `data-project@1`, level `auto`

### Source estate (final)

- ledger committed: 2026-12-12 06:14 UTC
- source revision: unknown
- generator: EKOS 1.8.3 (estate v5)

### Data product (Pagila rentals lakehouse (EKOS demo) — data documentation)

Every page is generated from the deployed plan (`lakehouse.lock.json`), the generated dbt project, mart descriptions, proposals, git history and collected run evidence. Edit only inside the marked manual sections — regeneration keeps them and replaces everything else.

|  |  |
|---|---|
| Pipeline repository | `pipeline` |
| Pipeline commit | `1413423` |
| Plan format | 3 |
| Source catalog (Trino) | `pagila` |
| Target catalog (Iceberg) | `iceberg` |
| Evidence collected | 2026-12-12 06:14 UTC |
| Pipeline commit date | 2026-12-12 |
