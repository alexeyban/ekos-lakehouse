---
title: "ADR-005 — Catalog: Polaris (Iceberg REST)"
order: 35
ekos_generated: true
doc_id: ADR
purpose: "One record per decision - context, decision, alternatives, rationale, consequences, status."
owner: "Solution Architect"
status: generated
version: 1.c469f6
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# ADR-005 — Catalog: Polaris (Iceberg REST)

- **Status:** Accepted
- **Kind:** platform

## Context

Open REST catalog. Settings in the plan: `target-catalog`: `iceberg`; `namespace-prefix`: `bronze_`.

## Decision

Bronze, silver and gold are Iceberg tables in Polaris.

## Alternatives

<!-- ekos:manual id="adr-005-alternatives" -->
_The options considered and why they were not taken._
<!-- /ekos:manual -->

## Rationale

<!-- ekos:manual id="adr-005-rationale" -->
_Why this option: the forces that decided it._
<!-- /ekos:manual -->

## Consequences

Pin versions; REST catalogs evolve fast.
