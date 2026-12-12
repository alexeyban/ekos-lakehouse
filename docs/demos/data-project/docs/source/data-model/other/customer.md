---
title: "CUSTOMER"
order: 6
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.61ae2c
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# CUSTOMER

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 999 row(s) when profiled

## What a row is

999 row(s) when profiled.

## Columns

11 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

| column | type | key | required | notes |
|---|---|---|---|---|
| `customer_id` | integer | PK | yes | default `nextval('customer_customer_id_seq'::regclass)`; 0 null(s), 999 distinct when profiled |
| `store_id` | integer | → [STORE](../../../source/data-model/other/store.md) | yes | 0 null(s), 2 distinct when profiled |
| `first_name` | text |  | yes | ⚠️ may hold personal data (person name); 0 null(s), 617 distinct when profiled |
| `last_name` | text |  | yes | ⚠️ may hold personal data (person name); 0 null(s), 605 distinct when profiled |
| `email` | text |  |  | ⚠️ may hold personal data (email); 0 null(s), 999 distinct when profiled |
| `address_id` | integer | → [ADDRESS](../../../source/data-model/other/address.md) | yes | ⚠️ may hold personal data (postal address); 0 null(s), 999 distinct when profiled |
| `activebool` | boolean |  | yes | default `true`; 0 null(s), 2 distinct when profiled |
| `create_date` | date |  | yes | default `CURRENT_DATE`; 0 null(s), 417 distinct when profiled |
| `last_update` | timestamp with time zone |  |  | default `now()`; 0 null(s), 874 distinct when profiled |
| `active` | integer |  |  | 0 null(s), 2 distinct when profiled |
| `uuid` | uuid |  | yes | default `uuidv7()`; 0 null(s), 999 distinct when profiled |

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

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="table.customer.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
