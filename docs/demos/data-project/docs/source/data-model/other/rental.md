---
title: "RENTAL"
order: 11
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.0a30e7
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# RENTAL

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 51805 row(s) when profiled

## What a row is

51805 row(s) when profiled.


## Columns

| column | type | key | not null | business name | references (code) | nulls | distinct |
|---|---|---|---|---|---|---|---|
| `rental_id` | integer | PK | yes |  |  | 0 | 51805 |
| `rental_date` | timestamp with time zone |  | yes |  |  | 0 | 51458 |
| `inventory_id` | integer |  | yes |  |  | 0 | 4580 |
| `customer_id` | integer |  | yes |  |  | 0 | 995 |
| `return_date` | timestamp with time zone |  |  |  |  | 238 | 51307 |
| `staff_id` | integer |  | yes |  |  | 0 | 2 |
| `last_update` | timestamp with time zone |  | yes |  |  | 0 | 29295 |
| `uuid` | uuid |  | yes |  |  | 0 | 51805 |

*references (code)* is the table the application model's code says a column points to; *Keys and references* below lists the constraints the database declares, then the references inferred from code and data. Counts come from the profile; no value is ever shown.

## Keys and references

**Declared — references**

| table | columns | on delete |
|---|---|---|
| [CUSTOMER](../../../source/data-model/other/customer.md) | rental.customer_id → customer.customer_id | RESTRICT |
| [INVENTORY](../../../source/data-model/other/inventory.md) | rental.inventory_id → inventory.inventory_id | RESTRICT |
| [STAFF](../../../source/data-model/other/staff.md) | rental.staff_id → staff.staff_id | RESTRICT |

**Declared — referenced by**

| table | columns | on delete |
|---|---|---|
| [PAYMENT_P2022_01](../../../source/data-model/payment/payment_p2022_01.md) | payment_p2022_01.rental_id → rental.rental_id | NO ACTION |
| [PAYMENT_P2022_02](../../../source/data-model/payment/payment_p2022_02.md) | payment_p2022_02.rental_id → rental.rental_id | NO ACTION |
| [PAYMENT_P2022_03](../../../source/data-model/payment/payment_p2022_03.md) | payment_p2022_03.rental_id → rental.rental_id | NO ACTION |
| [PAYMENT_P2022_04](../../../source/data-model/payment/payment_p2022_04.md) | payment_p2022_04.rental_id → rental.rental_id | NO ACTION |
| [PAYMENT_P2022_05](../../../source/data-model/payment/payment_p2022_05.md) | payment_p2022_05.rental_id → rental.rental_id | NO ACTION |
| [PAYMENT_P2022_06](../../../source/data-model/payment/payment_p2022_06.md) | payment_p2022_06.rental_id → rental.rental_id | NO ACTION |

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

| actor | name | declared | observed | window |
|---|---|---|---|---|
| routine | `last_updated` | write |  |  |
| routine | [public.get_customer_balance](../../../source/logic/public.get_customer_balance.md) | read |  |  |
| routine | [public.inventory_held_by_customer](../../../source/logic/public.inventory_held_by_customer.md) | read |  |  |
| routine | [public.inventory_in_stock](../../../source/logic/public.inventory_in_stock.md) | read |  |  |
| routine | `rental_by_category` | read |  |  |
| routine | `sales_by_film_category` | read |  |  |
| routine | `sales_by_store` | read |  |  |

## Notes

<!-- ekos:manual id="table.rental.notes" -->
_Business notes about this table._
<!-- /ekos:manual -->
