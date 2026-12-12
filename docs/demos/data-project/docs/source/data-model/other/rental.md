---
title: "RENTAL"
order: 11
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.291596
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# RENTAL

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 51805 row(s) when profiled

## What a row is

51805 row(s) when profiled.

## Columns

8 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

| column | type | key | required | notes |
|---|---|---|---|---|
| `rental_id` | integer | PK | yes | default `nextval('rental_rental_id_seq'::regclass)`; 0 null(s), 51805 distinct when profiled |
| `rental_date` | timestamp with time zone |  | yes | 0 null(s), 51458 distinct when profiled |
| `inventory_id` | integer | → [INVENTORY](../../../source/data-model/other/inventory.md) | yes | 0 null(s), 4580 distinct when profiled |
| `customer_id` | integer | → [CUSTOMER](../../../source/data-model/other/customer.md) | yes | 0 null(s), 995 distinct when profiled |
| `return_date` | timestamp with time zone |  |  | 238 null(s), 51307 distinct when profiled |
| `staff_id` | integer | → [STAFF](../../../source/data-model/other/staff.md) | yes | 0 null(s), 2 distinct when profiled |
| `last_update` | timestamp with time zone |  | yes | default `now()`; 0 null(s), 29295 distinct when profiled |
| `uuid` | uuid |  | yes | default `uuidv7()`; 0 null(s), 51805 distinct when profiled |

## Keys and references

**Declared — references**

| table | columns | on delete |
|---|---|---|
| [CUSTOMER](../../../source/data-model/other/customer.md) | rental.customer_id → customer.customer_id | RESTRICT |
| [INVENTORY](../../../source/data-model/other/inventory.md) | rental.inventory_id → inventory.inventory_id | RESTRICT |
| [STAFF](../../../source/data-model/other/staff.md) | rental.staff_id → staff.staff_id | RESTRICT |

**Declared — referenced by**

on delete: NO ACTION (all 6 rows).

| table | columns |
|---|---|
| [PAYMENT_P2022_01](../../../source/data-model/payment/payment_p2022_01.md) | payment_p2022_01.rental_id → rental.rental_id |
| [PAYMENT_P2022_02](../../../source/data-model/payment/payment_p2022_02.md) | payment_p2022_02.rental_id → rental.rental_id |
| [PAYMENT_P2022_03](../../../source/data-model/payment/payment_p2022_03.md) | payment_p2022_03.rental_id → rental.rental_id |
| [PAYMENT_P2022_04](../../../source/data-model/payment/payment_p2022_04.md) | payment_p2022_04.rental_id → rental.rental_id |
| [PAYMENT_P2022_05](../../../source/data-model/payment/payment_p2022_05.md) | payment_p2022_05.rental_id → rental.rental_id |
| [PAYMENT_P2022_06](../../../source/data-model/payment/payment_p2022_06.md) | payment_p2022_06.rental_id → rental.rental_id |

```mermaid
erDiagram
  CUSTOMER ||--o{ RENTAL : ""
  INVENTORY ||--o{ RENTAL : ""
  RENTAL ||--o{ PAYMENT_P2022_01 : ""
  RENTAL ||--o{ PAYMENT_P2022_02 : ""
  RENTAL ||--o{ PAYMENT_P2022_03 : ""
  RENTAL ||--o{ PAYMENT_P2022_04 : ""
  RENTAL ||--o{ PAYMENT_P2022_05 : ""
  RENTAL ||--o{ PAYMENT_P2022_06 : ""
  STAFF ||--o{ RENTAL : ""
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
| routine | [public.get_customer_balance](../../../source/logic/public.get_customer_balance.md) | read |
| routine | [public.inventory_held_by_customer](../../../source/logic/public.inventory_held_by_customer.md) | read |
| routine | [public.inventory_in_stock](../../../source/logic/public.inventory_in_stock.md) | read |
| routine | `rental_by_category` | read |
| routine | `sales_by_film_category` | read |
| routine | `sales_by_store` | read |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="table.rental.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
