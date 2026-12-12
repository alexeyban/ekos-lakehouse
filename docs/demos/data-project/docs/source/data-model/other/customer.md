---
title: "CUSTOMER"
order: 6
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.b8a6f8
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# CUSTOMER

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 999 row(s) when profiled

## What a row is

999 row(s) when profiled.


## Columns

| column | type | key | not null | business name | references (code) | nulls | distinct |
|---|---|---|---|---|---|---|---|
| `customer_id` | integer | PK | yes |  |  | 0 | 999 |
| `store_id` | integer |  | yes |  |  | 0 | 2 |
| `first_name` | text |  | yes |  |  | 0 | 617 |
| `last_name` | text |  | yes |  |  | 0 | 605 |
| `email` | text |  |  |  |  | 0 | 999 |
| `address_id` | integer |  | yes |  |  | 0 | 999 |
| `activebool` | boolean |  | yes |  |  | 0 | 2 |
| `create_date` | date |  | yes |  |  | 0 | 417 |
| `last_update` | timestamp with time zone |  |  |  |  | 0 | 874 |
| `active` | integer |  |  |  |  | 0 | 2 |
| `uuid` | uuid |  | yes |  |  | 0 | 999 |

*references (code)* is the table the application model's code says a column points to; *Keys and references* below lists the constraints the database declares, then the references inferred from code and data. Counts come from the profile; no value is ever shown.

## Keys and references

**Declared — references**

| table | columns | on delete |
|---|---|---|
| [ADDRESS](../../../source/data-model/other/address.md) | customer.address_id → address.address_id | RESTRICT |
| [STORE](../../../source/data-model/other/store.md) | customer.store_id → store.store_id | RESTRICT |

**Declared — referenced by**

| table | columns | on delete |
|---|---|---|
| [PAYMENT_P2022_01](../../../source/data-model/payment/payment_p2022_01.md) | payment_p2022_01.customer_id → customer.customer_id | NO ACTION |
| [PAYMENT_P2022_02](../../../source/data-model/payment/payment_p2022_02.md) | payment_p2022_02.customer_id → customer.customer_id | NO ACTION |
| [PAYMENT_P2022_03](../../../source/data-model/payment/payment_p2022_03.md) | payment_p2022_03.customer_id → customer.customer_id | NO ACTION |
| [PAYMENT_P2022_04](../../../source/data-model/payment/payment_p2022_04.md) | payment_p2022_04.customer_id → customer.customer_id | NO ACTION |
| [PAYMENT_P2022_05](../../../source/data-model/payment/payment_p2022_05.md) | payment_p2022_05.customer_id → customer.customer_id | NO ACTION |
| [PAYMENT_P2022_06](../../../source/data-model/payment/payment_p2022_06.md) | payment_p2022_06.customer_id → customer.customer_id | NO ACTION |
| [RENTAL](../../../source/data-model/other/rental.md) | rental.customer_id → customer.customer_id | RESTRICT |

```mermaid
erDiagram
  ADDRESS ||--o{ CUSTOMER : ""
  CUSTOMER ||--o{ PAYMENT_P2022_01 : ""
  CUSTOMER ||--o{ PAYMENT_P2022_02 : ""
  CUSTOMER ||--o{ PAYMENT_P2022_03 : ""
  CUSTOMER ||--o{ PAYMENT_P2022_04 : ""
  CUSTOMER ||--o{ PAYMENT_P2022_05 : ""
  CUSTOMER ||--o{ PAYMENT_P2022_06 : ""
  CUSTOMER ||--o{ RENTAL : ""
  STORE ||--o{ CUSTOMER : ""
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
| routine | `customer_list` | read |  |  |

## Notes

<!-- ekos:manual id="table.customer.notes" -->
_Business notes about this table._
<!-- /ekos:manual -->
