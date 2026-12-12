---
title: "ADR-001 — Load engine: Trino connectors"
order: 31
ekos_generated: true
doc_id: ADR
purpose: "One record per decision - context, decision, alternatives, rationale, consequences, status."
owner: "Solution Architect"
status: generated
version: 2.551c7b
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# ADR-001 — Load engine: Trino connectors

This decision record says what was decided about the platform, why, and what follows from it.

- **Status:** Accepted
- **Kind:** platform

## Context

EKOS must stay out of the data path. Settings in the plan: `source-catalog`: `pagila`; `target-catalog`: `iceberg`; `full-refresh-max-rows`: `5000000`.

## Decision

Trino `postgresql` → `iceberg` connectors move rows; EKOS only generates SQL.

## Consequences

Large tables load through one connection unless key-range splitting applies.

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="adr-001-alternatives" -->
<!-- The options considered and why they were not taken. -->
<!-- /ekos:manual -->
<!-- ekos:manual id="adr-001-rationale" -->
<!-- Why this option: the forces that decided it. -->
<!-- /ekos:manual -->
