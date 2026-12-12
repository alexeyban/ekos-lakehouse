---
title: "ADR-007 — Load pattern: full load, no delete detection"
order: 37
ekos_generated: true
doc_id: ADR
purpose: "One record per decision - context, decision, alternatives, rationale, consequences, status."
owner: "Solution Architect"
status: generated
version: 1.7b8f07
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# ADR-007 — Load pattern: full load, no delete detection

- **Status:** Accepted
- **Kind:** load pattern

## Context

Each source table gets the cheapest load mode its catalog facts prove safe.

## Decision

14 tables load this way; the generator recorded the evidence for each.

## Alternatives

<!-- ekos:manual id="adr-007-alternatives" -->
_The options considered and why they were not taken._
<!-- /ekos:manual -->

## Rationale

<!-- ekos:manual id="adr-007-rationale" -->
_Why this option: the forces that decided it._
<!-- /ekos:manual -->

## Consequences

A table changes pattern when its evidence changes (a trigger appears or disappears); the plan records it.

## Evidence

| Table | Watermark | Evidence | Notes |
|---|---|---|---|
| [public.actor](../../source/tables/public.actor.md) |  | about 200 rows |  |
| [public.address](../../source/tables/public.address.md) |  | about 1003 rows |  |
| [public.category](../../source/tables/public.category.md) |  | about 16 rows |  |
| [public.city](../../source/tables/public.city.md) |  | about 600 rows |  |
| [public.country](../../source/tables/public.country.md) |  | about 109 rows |  |
| [public.film](../../source/tables/public.film.md) |  | about 1000 rows |  |
| [public.film_actor](../../source/tables/public.film_actor.md) |  | about 5462 rows |  |
| [public.film_category](../../source/tables/public.film_category.md) |  | about 2367 rows |  |
| [public.film_embedding](../../source/tables/public.film_embedding.md) |  | about 1000 rows |  |
| [public.inventory](../../source/tables/public.inventory.md) |  | about 4581 rows |  |
| [public.language](../../source/tables/public.language.md) |  | about 6 rows |  |
| [public.payment](../../source/tables/public.payment.md) |  | about 51061 rows |  |
| [public.staff](../../source/tables/public.staff.md) |  | about 1500 rows |  |
| [public.store](../../source/tables/public.store.md) |  | about 500 rows |  |
