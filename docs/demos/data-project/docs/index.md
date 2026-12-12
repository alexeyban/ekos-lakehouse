---
title: "final — data documentation"
order: 0
ekos_generated: true
doc_id: HOME
purpose: "What this documentation covers, the numbers at a glance and where everything is."
owner: "Data Architect"
status: generated
version: 2.53538f
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# final — data documentation

Documentation of **final**, composed by EKOS from its knowledge ledger and the pipeline's own output: start with the guide for what you came to do; the reference sections below hold every table, column and rule.

<!-- ekos:manual id="home.purpose" -->
Monthly rentals and revenue per customer for the retention and finance teams, built from the Pagila rental database. *(Written by hand: this section is kept when the pages are regenerated.)*
<!-- /ekos:manual -->

## Start here

- **You analyse the data:** [the questions the marts answer](guide/questions.md), then the core entities in [the guide](guide/index.md).
- **You join the engineering team:** [the guide's engineering section](guide/index.md#if-you-join-the-engineering-team) — data flow, the standard silver pattern, runbooks.
- **You look after the data:** [what needs attention](guide/attention.md).
- **You review the architecture:** [the guide's architecture section](guide/index.md#if-you-review-the-architecture) and the appendix below.

## Contents

### Guide

- [Guide for readers](guide/index.md)

### Business

- [Business overview](business/index.md)
- [Glossary](business/glossary.md)
- [Business rules](business/business-rules.md)
- [Requirements and implemented constraints](business/requirements.md)

### Architecture

- [Logical data flow](architecture/data-flow.md)
- [Integration patterns](architecture/integration-patterns.md)
- [Data lifecycle](architecture/data-lifecycle.md)
- [Consumers](architecture/consumers.md)
- [System context (C4 level 1)](architecture/system-context.md)
- [Containers (C4 level 2)](architecture/containers.md)
- [Components (C4 level 3)](architecture/components.md)
- [Deployment](architecture/deployment.md)
- [Security architecture](architecture/security.md)
- [Technology stack](architecture/technology-stack.md)
- [Non-functional requirements](architecture/nfr.md)
- [Capacity](architecture/capacity.md)
- [Naming conventions](architecture/naming-conventions.md)
- [Architecture decision records](architecture/decisions/index.md)
- [Risk register](architecture/decisions/risks.md)
- [Technical debt register](architecture/decisions/tech-debt.md)

### Source

- [Source systems inventory](source/systems.md)
- [Source conceptual data model](source/conceptual-model.md)
- [Source logical data model](source/logical-model.md)
- [Source physical data model](source/physical-model.md)
- [Source data dictionary](source/data-dictionary.md)
- [Source logic](source/logic/index.md)
- [Document lifecycles](source/lifecycles/index.md)
- [Source schema history](source/history/index.md)
- [Source findings](source/findings/index.md)

### Target

- [Target conceptual data model](target/conceptual-model.md)
- [Target logical data model](target/logical-model.md)
- [Dimensional model](target/gold/dimensional-model.md)
- [History strategy](target/history-strategy.md)
- [Transformation specifications](target/transformations/index.md)
- [Target physical data model](target/physical-model.md)

### Lineage

- [Source-to-target mapping](lineage/source-to-target-mapping.md)
- [Lineage](lineage/index.md)

### Data quality

- [Data quality rules](quality/data-quality-rules.md)

### Governance

- [Target data dictionary](governance/data-dictionary.md)
- [PII and masking](governance/pii-and-security.md)
- [Data classification](governance/data-classification.md)
- [Data ownership](governance/data-ownership.md)
- [Metadata management](governance/metadata.md)

### Operations

- [Pipeline catalog](operations/pipeline-catalog.md)
- [Error handling](operations/error-handling.md)
- [Monitoring](operations/monitoring.md)
- [Runbooks](operations/runbooks/index.md)
- [Backup and recovery](operations/backup-recovery.md)
- [CI/CD](operations/ci-cd.md)
- [Changes](operations/schema-changes.md)
- [Operations overview](operations/index.md)

## At a glance

### Source estate (final)

|  | count |
|---|---|
| tables | 71 |
| tables in scope | 71 |
| functional areas | 3 |
| business entities (conceptual model) | 71 |
| foreign keys | 37 |
| routines | 9 |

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

## Appendix: documentation coverage

**Must: 21 of 21 generated** — the standard deliverables, which exist and which need a person: [Documentation coverage](coverage.md).

<details><summary>Provenance</summary>

- ledger committed: 2026-12-12T06:14:56Z
- ledger commit: 913d3335960f
- profile: `data-project@2`, level `auto`

**Source estate (final)**

- ledger committed: 2026-12-12 06:14 UTC
- source revision: unknown
- generator: EKOS 1.8.3 (estate v5)

**Data product (Pagila rentals lakehouse (EKOS demo) — data documentation)**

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

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="home-intro" -->
<!-- A one-paragraph introduction for readers new to this data product. -->
<!-- /ekos:manual -->
