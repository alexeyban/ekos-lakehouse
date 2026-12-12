---
title: "Metadata management"
order: 75
ekos_generated: true
doc_id: GOV-META
purpose: "How technical, business, operational and lineage metadata are kept, and the machine-readable exports."
owner: "Data Architect"
status: generated
version: 2.c99be5
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Metadata management

Where each kind of metadata about this data product is kept, and how a machine reads it.

| Metadata | Kept in | Shown on | Machine-readable |
|---|---|---|---|
| Technical: source catalog, bronze plan, types | `lakehouse.lock.json`; the EKOS ledger | [Source](../source/index.md), [Target](../target/index.md) | `lakehouse.lock.json`; `ekos export ossie`, `ekos export rdf` |
| Technical: models, columns, tests | the dbt project; `manifest.json`, `catalog.json` | [Data dictionary](../governance/data-dictionary.md) | dbt `manifest.json` / `catalog.json` |
| Business: terms, marts, rules, requirements | `lakehouse-docs.toml`, `marts/*.md`, `docs/requirements.yaml` | [Glossary](../business/glossary.md), [Business rules](../business/business-rules.md) | `_ekos/ids.json` (stable ids); `ekos export linkml` for confirmed source meanings |
| Operational: runs, health, reconciliation, test results | run facts in the EKOS ledger; collected evidence | [Data quality](../quality/index.md), [Pipeline catalog](../operations/pipeline-catalog.md) | `lakehouse status --json`, `lakehouse reconcile --json`, dbt `run_results.json` |
| Lineage: system, table, column | SQL parsed with sqlglot; dbt `ref()` / `source()` | [Lineage](../lineage/index.md), [Source-to-target mapping](../lineage/source-to-target-mapping.md) | `ekos export rdf` (lineage edges); `ekos sparql` |
| Governance: classification, owners, decisions | `lakehouse-docs.toml`, `[extensions.lakehouse.pii]`, review decisions in the ledger | [Classification](../governance/data-classification.md), [Decisions](../architecture/decisions/index.md) | — |

**This data product:** 18 silver and gold datasets, 102 columns (8 with a description), 142 data-quality rules.

## The machine-readable twin

`_model/` beside these pages (EKOS RFC 0297) holds the same content for tools and agents: one YAML file per dataset (`datasets/<layer>.<name>.yaml`, with the fields below), the source-to-target mapping (`stm.csv`), the rule registers (`dq-rules.yaml`, `business-rules.yaml`, `requirements.yaml`), the stable ids (`ids.json`), one OpenLineage document per job (`openlineage/`, design-time lineage) and a `manifest.json` with every file's SHA-256. `ekos docs check` tells when it no longer matches the pages or the ledger. Where it is published is `[docs.twin] publish` in `ekos.toml`; the other exports above stay where they are.

## Data element fields (ISO/IEC 11179)

What each silver and gold column (a data element) carries, and where:

| ISO/IEC 11179 field | Comes from | Shown on |
|---|---|---|
| Name | the model column | [Data dictionary](../governance/data-dictionary.md) |
| Definition | the source comment or the mart definition; empty when nobody wrote one | [Data dictionary](../governance/data-dictionary.md) |
| Data type / representation | the engine type and the logical type | [Data dictionary](../governance/data-dictionary.md) |
| Permissible values | `accepted_values` tests and source enum labels | [Data dictionary](../governance/data-dictionary.md) |
| Classification | the rules of the classification page | [Data dictionary](../governance/data-dictionary.md) |
| Provenance | the column's lineage roots and transformation steps | [Data dictionary](../governance/data-dictionary.md) |
| Steward | `[[owners]]`, per dataset | [Data ownership](../governance/data-ownership.md) |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="metadata-retention" -->
<!-- Who keeps the metadata stores, how long run evidence is kept, and where it is backed up. -->
<!-- /ekos:manual -->
