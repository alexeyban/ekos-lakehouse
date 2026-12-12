---
title: "ADR-005 — Catalog: Polaris (Iceberg REST)"
order: 35
ekos_generated: true
doc_id: ADR
purpose: "One record per decision - context, decision, alternatives, rationale, consequences, status."
owner: "Solution Architect"
status: generated
version: 2.8be671
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# ADR-005 — Catalog: Polaris (Iceberg REST)

This decision record says what was decided about the platform, why, and what follows from it.

- **Status:** Accepted
- **Kind:** platform

## Context

Open REST catalog. Settings in the plan: `target-catalog`: `iceberg`; `namespace-prefix`: `bronze_`.

## Decision

Bronze, silver and gold are Iceberg tables in Polaris.

## Consequences

Pin versions; REST catalogs evolve fast.

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="adr-005-alternatives" -->
<!-- The options considered and why they were not taken. -->
<!-- /ekos:manual -->
<!-- ekos:manual id="adr-005-rationale" -->
<!-- Why this option: the forces that decided it. -->
<!-- /ekos:manual -->
