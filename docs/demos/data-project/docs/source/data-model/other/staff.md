---
title: "STAFF"
order: 12
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.02e733
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# STAFF

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 1500 row(s) when profiled

## What a row is

1500 row(s) when profiled.

## Columns

11 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

| column | type | key | required | notes |
|---|---|---|---|---|
| `staff_id` | integer | PK | yes | default `nextval('staff_staff_id_seq'::regclass)`; 0 null(s), 1500 distinct when profiled |
| `first_name` | text |  | yes | ⚠️ may hold personal data (person name); 0 null(s), 1201 distinct when profiled |
| `last_name` | text |  | yes | ⚠️ may hold personal data (person name); 0 null(s), 453 distinct when profiled |
| `address_id` | integer | → [ADDRESS](../../../source/data-model/other/address.md) | yes | ⚠️ may hold personal data (postal address); 0 null(s), 552 distinct when profiled |
| `email` | text |  |  | ⚠️ may hold personal data (email); 0 null(s), 1500 distinct when profiled |
| `store_id` | integer | → [STORE](../../../source/data-model/other/store.md) | yes | 0 null(s), 475 distinct when profiled |
| `active` | boolean |  | yes | default `true`; 0 null(s), 1 distinct when profiled |
| `username` | text |  | yes | 0 null(s), 1499 distinct when profiled |
| `password` | text |  |  | ⚠️ may hold personal data (credential); 0 null(s), 1 distinct when profiled |
| `last_update` | timestamp with time zone |  | yes | default `now()`; 0 null(s), 1500 distinct when profiled |
| `picture` | bytea |  |  |  |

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

| actor | name | declared |
|---|---|---|
| routine | `last_updated` | write |
| routine | `sales_by_store` | read |
| routine | `staff_list` | read |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="table.staff.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
