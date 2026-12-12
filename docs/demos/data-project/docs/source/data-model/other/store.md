---
title: "STORE"
order: 13
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.6685f8
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# STORE

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 500 row(s) when profiled

## What a row is

500 row(s) when profiled.

## Columns

4 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

| column | type | key | required | notes |
|---|---|---|---|---|
| `store_id` | integer | PK | yes | default `nextval('store_store_id_seq'::regclass)`; 0 null(s), 500 distinct when profiled |
| `manager_staff_id` | integer |  | yes | 0 null(s), 500 distinct when profiled |
| `address_id` | integer | → [ADDRESS](../../../source/data-model/other/address.md) | yes | ⚠️ may hold personal data (postal address); 0 null(s), 325 distinct when profiled |
| `last_update` | timestamp with time zone |  | yes | default `now()`; 0 null(s), 500 distinct when profiled |

## Keys and references

**Declared — references**

| table | columns | on delete |
|---|---|---|
| [ADDRESS](../../../source/data-model/other/address.md) | store.address_id → address.address_id | RESTRICT |

**Declared — referenced by**

| table | columns | on delete |
|---|---|---|
| [CUSTOMER](../../../source/data-model/other/customer.md) | customer.store_id → store.store_id | RESTRICT |
| [INVENTORY](../../../source/data-model/other/inventory.md) | inventory.store_id → store.store_id | RESTRICT |
| [STAFF](../../../source/data-model/other/staff.md) | staff.store_id → store.store_id | NO ACTION |

```mermaid
erDiagram
  ADDRESS ||--o{ STORE : ""
  STORE ||--o{ CUSTOMER : ""
  STORE ||--o{ INVENTORY : ""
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

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="table.store.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
