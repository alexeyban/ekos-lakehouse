---
title: "Capacity"
order: 33
ekos_generated: true
doc_id: SA-CAP
purpose: "Row counts and growth per table; compute and storage."
owner: "Solution Architect"
status: generated
version: 2.24b459
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Capacity

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

Row counts and growth from the recorded runs. A full load reports the table's size, so growth is the change between runs; an incremental load reports the rows it appended, which is the growth itself.

Runs: 2 (all 16 rows).

| Table | Mode | Last run rows | Counted as | Growth (median) |
|---|---|---|---|---|
| [public.actor](../source/data-model/other/actor.md) | full | 200 | table size | +0 rows per run |
| [public.address](../source/data-model/other/address.md) | full | 1,003 | table size | +0 rows per run |
| [public.category](../source/data-model/other/category.md) | full | 16 | table size | +0 rows per run |
| [public.city](../source/data-model/other/city.md) | full | 600 | table size | +0 rows per run |
| [public.country](../source/data-model/other/country.md) | full | 109 | table size | +0 rows per run |
| [public.customer](../source/data-model/other/customer.md) | incremental | 86 | rows appended | 86 rows appended per run |
| [public.film](../source/data-model/other/film.md) | full | 1,000 | table size | +0 rows per run |
| [public.film_actor](../source/data-model/film/film_actor.md) | full | 5,462 | table size | +0 rows per run |
| [public.film_category](../source/data-model/film/film_category.md) | full | 2,367 | table size | +0 rows per run |
| [public.film_embedding](../source/data-model/film/film_embedding.md) | full | 1,000 | table size | +0 rows per run |
| [public.inventory](../source/data-model/other/inventory.md) | full | 4,581 | table size | +0 rows per run |
| [public.language](../source/data-model/other/language.md) | full | 6 | table size | +0 rows per run |
| [public.payment](../source/data-model/other/payment.md) | full | 51,061 | table size | +0 rows per run |
| [public.rental](../source/data-model/other/rental.md) | incremental | 1 | rows appended | 1 rows appended per run |
| [public.staff](../source/data-model/other/staff.md) | full | 1,500 | table size | +0 rows per run |
| [public.store](../source/data-model/other/store.md) | full | 500 | table size | +0 rows per run |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="capacity-compute" -->
<!-- Trino workers and memory, object-storage size per layer, expected growth for the next year. -->
<!-- /ekos:manual -->
