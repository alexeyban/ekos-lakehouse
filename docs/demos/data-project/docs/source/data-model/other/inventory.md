---
title: "INVENTORY"
order: 8
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.77af14
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# INVENTORY

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 4581 row(s) when profiled

## What a row is

4581 row(s) when profiled.

## Columns

4 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

| column | type | key | required | notes |
|---|---|---|---|---|
| `inventory_id` | integer | PK | yes | default `nextval('inventory_inventory_id_seq'::regclass)`; 0 null(s), 4581 distinct when profiled |
| `film_id` | integer | → [FILM](../../../source/data-model/other/film.md) | yes | 0 null(s), 958 distinct when profiled |
| `store_id` | integer | → [STORE](../../../source/data-model/other/store.md) | yes | 0 null(s), 2 distinct when profiled |
| `last_update` | timestamp with time zone |  | yes | default `now()`; 0 null(s), 4581 distinct when profiled |

## Keys and references

**Declared — references**

| table | columns | on delete |
|---|---|---|
| [FILM](../../../source/data-model/other/film.md) | inventory.film_id → film.film_id | RESTRICT |
| [STORE](../../../source/data-model/other/store.md) | inventory.store_id → store.store_id | RESTRICT |

**Declared — referenced by**

| table | columns | on delete |
|---|---|---|
| [RENTAL](../../../source/data-model/other/rental.md) | rental.inventory_id → inventory.inventory_id | RESTRICT |

```mermaid
erDiagram
  FILM ||--o{ INVENTORY : ""
  INVENTORY ||--o{ RENTAL : ""
  STORE ||--o{ INVENTORY : ""
```

## How it changes

- updates: **no_updated_column**
- deletes: **never_deleted_in_code**
- change log: **unknown**
- evidence: 0 citation(s)
- status: **hypothesis**

## Writers and readers

_Declared by code only: no usage statistics were read for this source, so a writer outside the code would not show here._

| actor | name | declared |
|---|---|---|
| routine | `last_updated` | write |
| routine | [public.film_in_stock](../../../source/logic/public.film_in_stock.md) | read |
| routine | [public.film_not_in_stock](../../../source/logic/public.film_not_in_stock.md) | read |
| routine | [public.get_customer_balance](../../../source/logic/public.get_customer_balance.md) | read |
| routine | [public.inventory_in_stock](../../../source/logic/public.inventory_in_stock.md) | read |
| routine | `rental_by_category` | read |
| routine | `sales_by_film_category` | read |
| routine | `sales_by_store` | read |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="table.inventory.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
