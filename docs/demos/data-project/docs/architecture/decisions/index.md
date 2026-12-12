---
title: "Architecture decision records"
order: 21
ekos_generated: true
doc_id: ADR
purpose: "One record per decision - context, decision, alternatives, rationale, consequences, status."
owner: "Solution Architect"
status: generated
version: 1.ed9893
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Architecture decision records

One record per decision: context, decision, alternatives, rationale, consequences and status (Proposed, Accepted, Deprecated, Superseded). Platform decisions come from RFC 0190 with the plan's settings; load patterns list their tables and the evidence for each; masking and refused tables are review decisions.

| ADR | Decision | Kind | Status |
|---|---|---|---|
| [ADR-001](../../architecture/decisions/ADR-001-load-engine-trino-connectors.md) | Load engine: Trino connectors | platform | Accepted |
| [ADR-002](../../architecture/decisions/ADR-002-change-capture-watermark-key-set-diff.md) | Change capture: watermark + key-set diff | platform | Accepted |
| [ADR-003](../../architecture/decisions/ADR-003-transforms-dbt-trino.md) | Transforms: dbt-trino | platform | Accepted |
| [ADR-004](../../architecture/decisions/ADR-004-orchestrator-dagster-generated-project.md) | Orchestrator: Dagster (generated project) | platform | Accepted |
| [ADR-005](../../architecture/decisions/ADR-005-catalog-polaris-iceberg-rest.md) | Catalog: Polaris (Iceberg REST) | platform | Accepted |
| [ADR-006](../../architecture/decisions/ADR-006-gold-authorship-draft-check-approve.md) | Gold authorship: draft, check, approve | platform | Accepted |
| [ADR-007](../../architecture/decisions/ADR-007-load-pattern-full-load-no-delete-detection.md) | Load pattern: full load, no delete detection | load pattern | Accepted |
| [ADR-008](../../architecture/decisions/ADR-008-load-pattern-incremental-on-a-watermark-deletes-by-key-set-diff.md) | Load pattern: incremental on a watermark, deletes by key-set diff | load pattern | Accepted |

## Registers

- [Risk register](../../architecture/decisions/risks.md)
- [Technical debt register](../../architecture/decisions/tech-debt.md)

## Project decisions

<!-- ekos:manual id="adr-project" -->
_Add decisions specific to this project (ADR-1xx): context, decision, consequences, date, approver._
<!-- /ekos:manual -->
