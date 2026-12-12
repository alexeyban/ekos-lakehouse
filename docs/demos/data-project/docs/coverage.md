---
title: "Documentation coverage"
order: 0
ekos_generated: true
doc_id: COVERAGE
purpose: "Which standard deliverables exist, which are partial, missing or need a person."
owner: "Data Architect"
status: generated
version: 2.ead7cc
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Documentation coverage

**Must: 21 of 21 generated.**

Every artifact of the `data-project@2` profile at level `auto`: whether EKOS generated it from evidence, whether a person has to write it, and what is still missing.

## Must

| id | artifact | owner | state | page | missing |
|---|---|---|---|---|---|
| `GUIDE` | Guide for readers | Data Architect | generated | [guide/index.md](guide/index.md) |  |
| `BUS-OVW` | Business overview | Data Owner | generated | [business/index.md](business/index.md) |  |
| `BUS-GLOSS` | Glossary | Data Steward | generated | [business/glossary.md](business/glossary.md) |  |
| `DA-SRC` | Source systems inventory | Data Architect | generated | [source/systems.md](source/systems.md) |  |
| `DM-SRC-LOG` | Source logical data model | Data Architect | generated | [source/logical-model.md](source/logical-model.md) |  |
| `DM-SRC-PHY` | Source physical data model | Data Architect | generated | [source/physical-model.md](source/physical-model.md) |  |
| `DM-SRC-DICT` | Source data dictionary | Data Steward | generated | [source/data-dictionary.md](source/data-dictionary.md) |  |
| `DM-TGT-LOG` | Target logical data model | Data Architect | generated | [target/logical-model.md](target/logical-model.md) |  |
| `PR-TR` | Transformation specifications | Data Engineer | generated | [target/transformations/index.md](target/transformations/index.md) |  |
| `DM-TGT-PHY` | Target physical data model | Data Engineer | generated | [target/physical-model.md](target/physical-model.md) |  |
| `PR-STM` | Source-to-target mapping | Data Engineer | generated | [lineage/source-to-target-mapping.md](lineage/source-to-target-mapping.md) |  |
| `PR-LIN` | Lineage | Data Engineer | generated | [lineage/index.md](lineage/index.md) |  |
| `DA-FLOW` | Logical data flow | Data Architect | generated | [architecture/data-flow.md](architecture/data-flow.md) |  |
| `SA-C4-1` | System context (C4 level 1) | Solution Architect | generated | [architecture/system-context.md](architecture/system-context.md) |  |
| `SA-C4-2` | Containers (C4 level 2) | Solution Architect | generated | [architecture/containers.md](architecture/containers.md) |  |
| `SA-C4-3` | Components (C4 level 3) | Solution Architect | generated | [architecture/components.md](architecture/components.md) |  |
| `SA-SEC` | Security architecture | Security Architect | generated | [architecture/security.md](architecture/security.md) |  |
| `SA-NFR` | Non-functional requirements | Solution Architect | generated | [architecture/nfr.md](architecture/nfr.md) |  |
| `ADR` | Architecture decision records | Solution Architect | generated | [architecture/decisions/index.md](architecture/decisions/index.md) |  |
| `DQ-RULES` | Data quality rules | Data Steward | generated | [quality/data-quality-rules.md](quality/data-quality-rules.md) |  |
| `DM-TGT-DICT` | Target data dictionary | Data Steward | generated | [governance/data-dictionary.md](governance/data-dictionary.md) |  |

## Should

| id | artifact | owner | state | page | missing |
|---|---|---|---|---|---|
| `PR-BR` | Business rules | Business Analyst | generated | [business/business-rules.md](business/business-rules.md) |  |
| `BUS-REQ` | Requirements and implemented constraints | Business Analyst | generated | [business/requirements.md](business/requirements.md) |  |
| `DM-SRC-CON` | Source conceptual data model | Data Architect | generated | [source/conceptual-model.md](source/conceptual-model.md) |  |
| `SRC-LOGIC` | Source logic | Data Architect | generated | [source/logic/index.md](source/logic/index.md) |  |
| `SRC-LIFE` | Document lifecycles | Business Analyst | generated | [source/lifecycles/index.md](source/lifecycles/index.md) |  |
| `SRC-HIST` | Source schema history | Data Architect | generated | [source/history/index.md](source/history/index.md) |  |
| `SRC-FIND` | Source findings | Data Architect | generated | [source/findings/index.md](source/findings/index.md) |  |
| `SRC-TALEND` | Recovered Talend jobs | Data Engineer | not requested |  | nothing to show: estate wrote no source/talend/index.md |
| `DM-TGT-CON` | Target conceptual data model | Data Architect | generated | [target/conceptual-model.md](target/conceptual-model.md) |  |
| `DM-TGT-DIM` | Dimensional model | Data Architect | generated | [target/gold/dimensional-model.md](target/gold/dimensional-model.md) |  |
| `DM-TGT-SCD` | History strategy | Data Architect | generated | [target/history-strategy.md](target/history-strategy.md) |  |
| `DA-INT` | Integration patterns | Data Architect | generated | [architecture/integration-patterns.md](architecture/integration-patterns.md) |  |
| `DA-LIFE` | Data lifecycle | Data Architect | generated | [architecture/data-lifecycle.md](architecture/data-lifecycle.md) |  |
| `DA-CONS` | Consumers | Data Owner | generated | [architecture/consumers.md](architecture/consumers.md) |  |
| `SA-DEPL` | Deployment | Solution Architect | generated | [architecture/deployment.md](architecture/deployment.md) |  |
| `SA-STACK` | Technology stack | Solution Architect | generated | [architecture/technology-stack.md](architecture/technology-stack.md) |  |
| `SA-CAP` | Capacity | Solution Architect | generated | [architecture/capacity.md](architecture/capacity.md) |  |
| `REF-NAMING` | Naming conventions | Data Architect | generated | [architecture/naming-conventions.md](architecture/naming-conventions.md) |  |
| `RISK` | Risk register | Solution Architect | generated | [architecture/decisions/risks.md](architecture/decisions/risks.md) |  |
| `GOV-PII` | PII and masking | Data Protection Officer | generated | [governance/pii-and-security.md](governance/pii-and-security.md) |  |
| `GOV-CLASS` | Data classification | Data Protection Officer | generated | [governance/data-classification.md](governance/data-classification.md) |  |
| `GOV-OWN` | Data ownership | Data Owner | generated | [governance/data-ownership.md](governance/data-ownership.md) |  |
| `GOV-ACL` | Access control | Security Architect | not requested |  | available with --profile should |
| `GOV-META` | Metadata management | Data Architect | generated | [governance/metadata.md](governance/metadata.md) |  |
| `PR-CAT` | Pipeline catalog | Data Engineer | generated | [operations/pipeline-catalog.md](operations/pipeline-catalog.md) |  |
| `PR-ERR` | Error handling | Data Engineer | generated | [operations/error-handling.md](operations/error-handling.md) |  |
| `OPS-MON` | Monitoring | Platform Engineer | generated | [operations/monitoring.md](operations/monitoring.md) |  |
| `OPS-RB` | Runbooks | Platform Engineer | generated | [operations/runbooks/index.md](operations/runbooks/index.md) |  |
| `OPS-BR` | Backup and recovery | Platform Engineer | generated | [operations/backup-recovery.md](operations/backup-recovery.md) |  |
| `OPS-CICD` | CI/CD | Platform Engineer | generated | [operations/ci-cd.md](operations/ci-cd.md) |  |
| `OPS-CHG` | Changes | Data Engineer | generated | [operations/schema-changes.md](operations/schema-changes.md) |  |
| `OPS-IDX` | Operations overview | Platform Engineer | generated | [operations/index.md](operations/index.md) |  |

## Enterprise

| id | artifact | owner | state | page | missing |
|---|---|---|---|---|---|
| `DEBT` | Technical debt register | Solution Architect | generated | [architecture/decisions/tech-debt.md](architecture/decisions/tech-debt.md) |  |
| `ROADMAP` | Roadmap | Data Owner | not requested |  | available with --profile enterprise |
| `ENT-MDM` | Master data management | Data Owner | not requested |  | available with --profile enterprise |
| `ENT-GOVF` | Governance framework | Data Owner | not requested |  | available with --profile enterprise |
| `ENT-PIA` | Privacy impact assessment | Data Protection Officer | not requested |  | available with --profile enterprise |
| `ENT-COMP` | Compliance mapping | Data Protection Officer | not requested |  | available with --profile enterprise |
| `ENT-MAT` | Maturity assessment | Data Owner | not requested |  | available with --profile enterprise |
| `OPS-DR` | Disaster recovery | Platform Engineer | not requested |  | available with --profile enterprise |

## Pages outside the standard

Every generated page belongs to an artifact.

## Merged pages

- `estate:findings/risks.md → architecture/decisions/risks.md`
- `estate:findings/tech-debt.md → architecture/decisions/tech-debt.md`
- `estate:glossary/index.md → business/glossary.md`
- `lakehouse-docs:architecture/decisions/risks.md → architecture/decisions/risks.md`
- `lakehouse-docs:architecture/decisions/tech-debt.md → architecture/decisions/tech-debt.md`
- `lakehouse-docs:business/glossary.md → business/glossary.md`
- `lakehouse-docs:index.md → index.md`
