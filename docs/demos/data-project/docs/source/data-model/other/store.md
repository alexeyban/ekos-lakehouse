---
title: "STORE"
order: 13
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.ae0dbe
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# STORE

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 500 row(s) when profiled

## What a row is

500 row(s) when profiled.


## Columns

| column | type | key | not null | business name | references (code) | nulls | distinct |
|---|---|---|---|---|---|---|---|
| `store_id` | integer | PK | yes |  |  | 0 | 500 |
| `manager_staff_id` | integer |  | yes |  |  | 0 | 500 |
| `address_id` | integer |  | yes |  |  | 0 | 325 |
| `last_update` | timestamp with time zone |  | yes |  |  | 0 | 500 |

*references (code)* is the table the application model's code says a column points to; *Keys and references* below lists the constraints the database declares, then the references inferred from code and data. Counts come from the profile; no value is ever shown.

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

## Notes

<!-- ekos:manual id="table.store.notes" -->
_Business notes about this table._
<!-- /ekos:manual -->
