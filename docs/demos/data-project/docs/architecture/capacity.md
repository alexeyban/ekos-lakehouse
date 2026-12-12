---
title: "Capacity"
order: 33
ekos_generated: true
doc_id: SA-CAP
purpose: "Row counts and growth per table; compute and storage."
owner: "Solution Architect"
status: generated
version: 1.1de741
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Capacity

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

Row counts and growth from the recorded runs. A full load reports the table's size, so growth is the change between runs; an incremental load reports the rows it appended, which is the growth itself.

| Table | Mode | Last run rows | Counted as | Growth (median) | Runs |
|---|---|---|---|---|---|
| [public.actor](../source/tables/public.actor.md) | full | 200 | table size | +0 rows per run | 2 |
| [public.address](../source/tables/public.address.md) | full | 1,003 | table size | +0 rows per run | 2 |
| [public.category](../source/tables/public.category.md) | full | 16 | table size | +0 rows per run | 2 |
| [public.city](../source/tables/public.city.md) | full | 600 | table size | +0 rows per run | 2 |
| [public.country](../source/tables/public.country.md) | full | 109 | table size | +0 rows per run | 2 |
| [public.customer](../source/tables/public.customer.md) | incremental | 86 | rows appended | 86 rows appended per run | 2 |
| [public.film](../source/tables/public.film.md) | full | 1,000 | table size | +0 rows per run | 2 |
| [public.film_actor](../source/tables/public.film_actor.md) | full | 5,462 | table size | +0 rows per run | 2 |
| [public.film_category](../source/tables/public.film_category.md) | full | 2,367 | table size | +0 rows per run | 2 |
| [public.film_embedding](../source/tables/public.film_embedding.md) | full | 1,000 | table size | +0 rows per run | 2 |
| [public.inventory](../source/tables/public.inventory.md) | full | 4,581 | table size | +0 rows per run | 2 |
| [public.language](../source/tables/public.language.md) | full | 6 | table size | +0 rows per run | 2 |
| [public.payment](../source/tables/public.payment.md) | full | 51,061 | table size | +0 rows per run | 2 |
| [public.rental](../source/tables/public.rental.md) | incremental | 1 | rows appended | 1 rows appended per run | 2 |
| [public.staff](../source/tables/public.staff.md) | full | 1,500 | table size | +0 rows per run | 2 |
| [public.store](../source/tables/public.store.md) | full | 500 | table size | +0 rows per run | 2 |

## Compute and storage

<!-- ekos:manual id="capacity-compute" -->
_Trino workers and memory, object-storage size per layer, expected growth for the next year._
<!-- /ekos:manual -->
