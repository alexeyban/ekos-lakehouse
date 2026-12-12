---
title: "STAFF"
order: 12
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.4733ad
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# STAFF

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 1500 row(s) when profiled

## What a row is

1500 row(s) when profiled.


## Columns

| column | type | key | not null | business name | references (code) | nulls | distinct |
|---|---|---|---|---|---|---|---|
| `staff_id` | integer | PK | yes |  |  | 0 | 1500 |
| `first_name` | text |  | yes |  |  | 0 | 1201 |
| `last_name` | text |  | yes |  |  | 0 | 453 |
| `address_id` | integer |  | yes |  |  | 0 | 552 |
| `email` | text |  |  |  |  | 0 | 1500 |
| `store_id` | integer |  | yes |  |  | 0 | 475 |
| `active` | boolean |  | yes |  |  | 0 | 1 |
| `username` | text |  | yes |  |  | 0 | 1499 |
| `password` | text |  |  |  |  | 0 | 1 |
| `last_update` | timestamp with time zone |  | yes |  |  | 0 | 1500 |
| `picture` | bytea |  |  |  |  | 1500 |  |

*references (code)* is the table the application model's code says a column points to; *Keys and references* below lists the constraints the database declares, then the references inferred from code and data. Counts come from the profile; no value is ever shown.

## Keys and references

**Declared — references**

| table | columns | on delete |
|---|---|---|
| [ADDRESS](../../../source/data-model/other/address.md) | staff.address_id → address.address_id | RESTRICT |
| [STORE](../../../source/data-model/other/store.md) | staff.store_id → store.store_id | NO ACTION |

**Declared — referenced by**

| table | columns | on delete |
|---|---|---|
| [PAYMENT_P2022_01](../../../source/data-model/payment/payment_p2022_01.md) | payment_p2022_01.staff_id → staff.staff_id | NO ACTION |
| [PAYMENT_P2022_02](../../../source/data-model/payment/payment_p2022_02.md) | payment_p2022_02.staff_id → staff.staff_id | NO ACTION |
| [PAYMENT_P2022_03](../../../source/data-model/payment/payment_p2022_03.md) | payment_p2022_03.staff_id → staff.staff_id | NO ACTION |
| [PAYMENT_P2022_04](../../../source/data-model/payment/payment_p2022_04.md) | payment_p2022_04.staff_id → staff.staff_id | NO ACTION |
| [PAYMENT_P2022_05](../../../source/data-model/payment/payment_p2022_05.md) | payment_p2022_05.staff_id → staff.staff_id | NO ACTION |
| [PAYMENT_P2022_06](../../../source/data-model/payment/payment_p2022_06.md) | payment_p2022_06.staff_id → staff.staff_id | NO ACTION |
| [RENTAL](../../../source/data-model/other/rental.md) | rental.staff_id → staff.staff_id | RESTRICT |

```mermaid
erDiagram
  ADDRESS ||--o{ STAFF : ""
  STAFF ||--o{ PAYMENT_P2022_01 : ""
  STAFF ||--o{ PAYMENT_P2022_02 : ""
  STAFF ||--o{ PAYMENT_P2022_03 : ""
  STAFF ||--o{ PAYMENT_P2022_04 : ""
  STAFF ||--o{ PAYMENT_P2022_05 : ""
  STAFF ||--o{ PAYMENT_P2022_06 : ""
  STAFF ||--o{ RENTAL : ""
  STORE ||--o{ STAFF : ""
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
| routine | `sales_by_store` | read |  |  |
| routine | `staff_list` | read |  |  |

## Notes

<!-- ekos:manual id="table.staff.notes" -->
_Business notes about this table._
<!-- /ekos:manual -->
