---
title: "ADR-007 — Load pattern: full load, no delete detection"
order: 37
ekos_generated: true
doc_id: ADR
purpose: "One record per decision - context, decision, alternatives, rationale, consequences, status."
owner: "Solution Architect"
status: generated
version: 2.5d0a44
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# ADR-007 — Load pattern: full load, no delete detection

This decision record says what was decided about the load pattern, why, and what follows from it.

- **Status:** Accepted
- **Kind:** load pattern

## Context

Each source table gets the cheapest load mode its catalog facts prove safe.

## Decision

14 tables load this way; the generator recorded the evidence for each.

## Consequences

A table changes pattern when its evidence changes (a trigger appears or disappears); the plan records it.

## Evidence

| Table | Evidence |
|---|---|
| [public.actor](../../source/data-model/other/actor.md) | about 200 rows |
| [public.address](../../source/data-model/other/address.md) | about 1003 rows |
| [public.category](../../source/data-model/other/category.md) | about 16 rows |
| [public.city](../../source/data-model/other/city.md) | about 600 rows |
| [public.country](../../source/data-model/other/country.md) | about 109 rows |
| [public.film](../../source/data-model/other/film.md) | about 1000 rows |
| [public.film_actor](../../source/data-model/film/film_actor.md) | about 5462 rows |
| [public.film_category](../../source/data-model/film/film_category.md) | about 2367 rows |
| [public.film_embedding](../../source/data-model/film/film_embedding.md) | about 1000 rows |
| [public.inventory](../../source/data-model/other/inventory.md) | about 4581 rows |
| [public.language](../../source/data-model/other/language.md) | about 6 rows |
| [public.payment](../../source/data-model/other/payment.md) | about 51061 rows |
| [public.staff](../../source/data-model/other/staff.md) | about 1500 rows |
| [public.store](../../source/data-model/other/store.md) | about 500 rows |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="adr-007-alternatives" -->
<!-- The options considered and why they were not taken. -->
<!-- /ekos:manual -->
<!-- ekos:manual id="adr-007-rationale" -->
<!-- Why this option: the forces that decided it. -->
<!-- /ekos:manual -->
