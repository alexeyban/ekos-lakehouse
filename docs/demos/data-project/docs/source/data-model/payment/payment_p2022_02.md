---
title: "PAYMENT_P2022_02"
order: 2
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.e50719
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# PAYMENT_P2022_02

Area [PAYMENT](../../../source/data-model/payment/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 2401 row(s) when profiled

## What a row is

2401 row(s) when profiled.


## Columns

| column | type | key | not null | business name | references (code) | nulls | distinct |
|---|---|---|---|---|---|---|---|
| `payment_id` | integer | PK | yes |  |  | 0 | 2401 |
| `customer_id` | integer |  | yes |  |  | 0 | 592 |
| `staff_id` | integer |  | yes |  |  | 0 | 2 |
| `rental_id` | integer |  | yes |  |  | 0 | 2401 |
| `amount` | numeric(5,2) |  | yes |  |  | 0 | 16 |
| `payment_date` | timestamp with time zone | PK | yes |  |  | 0 | 2401 |
| `uuid` | uuid |  | yes |  |  | 0 | 2401 |

*references (code)* is the table the application model's code says a column points to; *Keys and references* below lists the constraints the database declares, then the references inferred from code and data. Counts come from the profile; no value is ever shown.

## Keys and references

**Declared — references**

| table | columns | on delete |
|---|---|---|
| [CUSTOMER](../../../source/data-model/other/customer.md) | payment_p2022_02.customer_id → customer.customer_id | NO ACTION |
| [RENTAL](../../../source/data-model/other/rental.md) | payment_p2022_02.rental_id → rental.rental_id | NO ACTION |
| [STAFF](../../../source/data-model/other/staff.md) | payment_p2022_02.staff_id → staff.staff_id | NO ACTION |

**Declared — referenced by**

_None._

```mermaid
erDiagram
  CUSTOMER ||--o{ PAYMENT_P2022_02 : ""
  RENTAL ||--o{ PAYMENT_P2022_02 : ""
  STAFF ||--o{ PAYMENT_P2022_02 : ""
```

## How it changes

- updates: **no_updated_column**
- deletes: **never_deleted_in_code**
- change log: **unknown**
- evidence: 0 citation(s)
- status: **hypothesis**

## Notes

<!-- ekos:manual id="table.payment_p2022_02.notes" -->
_Business notes about this table._
<!-- /ekos:manual -->
