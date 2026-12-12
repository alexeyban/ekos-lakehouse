---
title: "ADR-002 — Change capture: watermark + key-set diff"
order: 32
ekos_generated: true
doc_id: ADR
purpose: "One record per decision - context, decision, alternatives, rationale, consequences, status."
owner: "Solution Architect"
status: generated
version: 1.965440
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# ADR-002 — Change capture: watermark + key-set diff

- **Status:** Accepted
- **Kind:** platform

## Context

No Kafka/Debezium in a self-serve install. Settings in the plan: `watermarks`: `public.customer` = `last_update`, `public.rental` = `last_update`.

## Decision

Incremental only where a BEFORE UPDATE trigger proves the watermark; deletes by key-set diff.

## Alternatives

<!-- ekos:manual id="adr-002-alternatives" -->
_The options considered and why they were not taken._
<!-- /ekos:manual -->

## Rationale

<!-- ekos:manual id="adr-002-rationale" -->
_Why this option: the forces that decided it._
<!-- /ekos:manual -->

## Consequences

Updates without a proven watermark need full loads; reconciliation catches divergence.
