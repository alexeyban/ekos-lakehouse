---
title: "ADR-008 — Load pattern: incremental on a watermark, deletes by key-set diff"
order: 38
ekos_generated: true
doc_id: ADR
purpose: "One record per decision - context, decision, alternatives, rationale, consequences, status."
owner: "Solution Architect"
status: generated
version: 1.78cc9b
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# ADR-008 — Load pattern: incremental on a watermark, deletes by key-set diff

- **Status:** Accepted
- **Kind:** load pattern

## Context

Each source table gets the cheapest load mode its catalog facts prove safe.

## Decision

2 tables load this way; the generator recorded the evidence for each.

## Alternatives

<!-- ekos:manual id="adr-008-alternatives" -->
_The options considered and why they were not taken._
<!-- /ekos:manual -->

## Rationale

<!-- ekos:manual id="adr-008-rationale" -->
_Why this option: the forces that decided it._
<!-- /ekos:manual -->

## Consequences

A table changes pattern when its evidence changes (a trigger appears or disappears); the plan records it.

## Evidence

| Table | Watermark | Evidence | Notes |
|---|---|---|---|
| [public.customer](../../source/tables/public.customer.md) | `last_update` | last_update declared as the watermark in settings; trigger last_updated runs last_updated() before every update and assigns NEW.last_update; last_updated() body sha256 df2a5d93f0f45c50; primary key (customer_id) allows a key-set diff for deletes |  |
| [public.rental](../../source/tables/public.rental.md) | `last_update` | last_update declared as the watermark in settings; trigger last_updated runs last_updated() before every update and assigns NEW.last_update; last_updated() body sha256 df2a5d93f0f45c50; primary key (rental_id) allows a key-set diff for deletes |  |
