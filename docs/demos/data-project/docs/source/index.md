---
title: "Source"
order: 30
ekos_generated: true
doc_id: DA-SRC
purpose: "Every source system with its technology, data, connection, refresh, volume and limitations."
owner: "Data Architect"
status: generated
version: 2.d93f09
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Source

Source: **PostgreSQL 18 (Pagila sample database)**, read through Trino catalog `pagila`. [ER diagram](../source/er-diagram.md) · [Source-to-target mapping](../lineage/source-to-target-mapping.md)

<!-- ekos:manual id="source-description" -->
The rental OLTP database of the store front-ends. Public sample data (PostgreSQL License).
<!-- /ekos:manual -->

## Tables

| Table | Columns | Primary key | FKs out | Referenced by | Load | PII candidates |
|---|---|---|---|---|---|---|
| [public.actor](../source/data-model/other/actor.md) | 4 | actor_id | 0 | 1 | full | first_name, last_name |
| [public.address](../source/data-model/other/address.md) | 8 | address_id | 1 | 3 | full | address_id, address, address2, postal_code, phone |
| [public.category](../source/data-model/other/category.md) | 3 | category_id | 0 | 1 | full |  |
| [public.city](../source/data-model/other/city.md) | 4 | city_id | 1 | 1 | full |  |
| [public.country](../source/data-model/other/country.md) | 3 | country_id | 0 | 1 | full |  |
| [public.customer](../source/data-model/other/customer.md) | 11 | customer_id | 2 | 1 | incremental | first_name, last_name, email, address_id |
| [public.film](../source/data-model/other/film.md) | 15 | film_id | 2 | 4 | full |  |
| [public.film_actor](../source/data-model/film/film_actor.md) | 3 | actor_id, film_id | 2 | 0 | full |  |
| [public.film_category](../source/data-model/film/film_category.md) | 3 | film_id, category_id | 2 | 0 | full |  |
| [public.film_embedding](../source/data-model/film/film_embedding.md) | 3 | film_id | 1 | 0 | full |  |
| [public.inventory](../source/data-model/other/inventory.md) | 4 | inventory_id | 2 | 1 | full |  |
| [public.language](../source/data-model/other/language.md) | 3 | language_id | 0 | 2 | full |  |
| [public.payment](../source/data-model/other/payment.md) | 7 | payment_date, payment_id | 0 | 0 | full |  |
| [public.rental](../source/data-model/other/rental.md) | 8 | rental_id | 3 | 0 | incremental |  |
| [public.staff](../source/data-model/other/staff.md) | 11 | staff_id | 2 | 1 | full | first_name, last_name, address_id, email, password |
| [public.store](../source/data-model/other/store.md) | 4 | store_id | 1 | 3 | full | address_id |

## Refused tables

_None: every source table has a faithful landing._

The systems these tables come from, with connection, refresh, volume and class: [Source systems](../source/systems.md).
