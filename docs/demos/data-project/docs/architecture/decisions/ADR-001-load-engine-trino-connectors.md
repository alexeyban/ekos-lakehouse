---
title: "ADR-001 — Load engine: Trino connectors"
order: 31
ekos_generated: true
doc_id: ADR
purpose: "One record per decision - context, decision, alternatives, rationale, consequences, status."
owner: "Solution Architect"
status: generated
version: 1.7ad722
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# ADR-001 — Load engine: Trino connectors

- **Status:** Accepted
- **Kind:** platform

## Context

EKOS must stay out of the data path. Settings in the plan: `source-catalog`: `pagila`; `target-catalog`: `iceberg`; `full-refresh-max-rows`: `5000000`.

## Decision

Trino `postgresql` → `iceberg` connectors move rows; EKOS only generates SQL.

## Alternatives

<!-- ekos:manual id="adr-001-alternatives" -->
_The options considered and why they were not taken._
<!-- /ekos:manual -->

## Rationale

<!-- ekos:manual id="adr-001-rationale" -->
_Why this option: the forces that decided it._
<!-- /ekos:manual -->

## Consequences

Large tables load through one connection unless key-range splitting applies.
