---
title: "Architecture decision records"
order: 21
ekos_generated: true
doc_id: ADR
purpose: "One record per decision - context, decision, alternatives, rationale, consequences, status."
owner: "Solution Architect"
status: generated
version: 2.486cee
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Architecture decision records

One record per decision: context, decision, alternatives, rationale, consequences and status (Proposed, Accepted, Deprecated, Superseded). Platform decisions come from RFC 0190 with the plan's settings; load patterns list their tables and the evidence for each; masking and refused tables are review decisions.

Status: Accepted (all 8 rows).

| ADR | Decision | Kind |
|---|---|---|
| [ADR-001](../../architecture/decisions/ADR-001-load-engine-trino-connectors.md) | Load engine: Trino connectors | platform |
| [ADR-002](../../architecture/decisions/ADR-002-change-capture-watermark-key-set-diff.md) | Change capture: watermark + key-set diff | platform |
| [ADR-003](../../architecture/decisions/ADR-003-transforms-dbt-trino.md) | Transforms: dbt-trino | platform |
| [ADR-004](../../architecture/decisions/ADR-004-orchestrator-dagster-generated-project.md) | Orchestrator: Dagster (generated project) | platform |
| [ADR-005](../../architecture/decisions/ADR-005-catalog-polaris-iceberg-rest.md) | Catalog: Polaris (Iceberg REST) | platform |
| [ADR-006](../../architecture/decisions/ADR-006-gold-authorship-draft-check-approve.md) | Gold authorship: draft, check, approve | platform |
| [ADR-007](../../architecture/decisions/ADR-007-load-pattern-full-load-no-delete-detection.md) | Load pattern: full load, no delete detection | load pattern |
| [ADR-008](../../architecture/decisions/ADR-008-load-pattern-incremental-on-a-watermark-deletes-by-key-set-diff.md) | Load pattern: incremental on a watermark, deletes by key-set diff | load pattern |

## Registers

- [Risk register](../../architecture/decisions/risks.md)
- [Technical debt register](../../architecture/decisions/tech-debt.md)

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="adr-project" -->
<!-- Add decisions specific to this project (ADR-1xx): context, decision, consequences, date, approver. -->
<!-- /ekos:manual -->
