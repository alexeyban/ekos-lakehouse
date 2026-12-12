---
title: "ADR-008 — Load pattern: incremental on a watermark, deletes by key-set diff"
order: 38
ekos_generated: true
doc_id: ADR
purpose: "One record per decision - context, decision, alternatives, rationale, consequences, status."
owner: "Solution Architect"
status: generated
version: 2.b850f1
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# ADR-008 — Load pattern: incremental on a watermark, deletes by key-set diff

This decision record says what was decided about the load pattern, why, and what follows from it.

- **Status:** Accepted
- **Kind:** load pattern

## Context

Each source table gets the cheapest load mode its catalog facts prove safe.

## Decision

2 tables load this way; the generator recorded the evidence for each.

## Consequences

A table changes pattern when its evidence changes (a trigger appears or disappears); the plan records it.

## Evidence

| Table | Watermark | Evidence | Notes |
|---|---|---|---|
| [public.customer](../../source/data-model/other/customer.md) | `last_update` | last_update declared as the watermark in settings; trigger last_updated runs last_updated() before every update and assigns NEW.last_update; last_updated() body sha256 df2a5d93f0f45c50; primary key (customer_id) allows a key-set diff for deletes |  |
| [public.rental](../../source/data-model/other/rental.md) | `last_update` | last_update declared as the watermark in settings; trigger last_updated runs last_updated() before every update and assigns NEW.last_update; last_updated() body sha256 df2a5d93f0f45c50; primary key (rental_id) allows a key-set diff for deletes |  |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="adr-008-alternatives" -->
<!-- The options considered and why they were not taken. -->
<!-- /ekos:manual -->
<!-- ekos:manual id="adr-008-rationale" -->
<!-- Why this option: the forces that decided it. -->
<!-- /ekos:manual -->
