---
title: "PAYMENT_P2022_02"
order: 2
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.a3bffa
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# PAYMENT_P2022_02

Area [PAYMENT](../../../source/data-model/payment/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 2401 row(s) when profiled

## What a row is

2401 row(s) when profiled.

## Columns

7 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

required: yes (all 7 rows).

| column | type | key | notes |
|---|---|---|---|
| `payment_id` | integer | PK | default `nextval('payment_payment_id_seq'::regclass)`; 0 null(s), 2401 distinct when profiled |
| `customer_id` | integer | → [CUSTOMER](../../../source/data-model/other/customer.md) | 0 null(s), 592 distinct when profiled |
| `staff_id` | integer | → [STAFF](../../../source/data-model/other/staff.md) | 0 null(s), 2 distinct when profiled |
| `rental_id` | integer | → [RENTAL](../../../source/data-model/other/rental.md) | 0 null(s), 2401 distinct when profiled |
| `amount` | numeric(5,2) |  | 0 null(s), 16 distinct when profiled |
| `payment_date` | timestamp with time zone | PK | 0 null(s), 2401 distinct when profiled |
| `uuid` | uuid |  | default `uuidv7()`; 0 null(s), 2401 distinct when profiled |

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

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="table.payment_p2022_02.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
