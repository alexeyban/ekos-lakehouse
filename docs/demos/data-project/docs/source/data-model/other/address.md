---
title: "ADDRESS"
order: 2
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.714934
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# ADDRESS

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 1003 row(s) when profiled

## What a row is

1003 row(s) when profiled.


## Columns

| column | type | key | not null | business name | references (code) | nulls | distinct |
|---|---|---|---|---|---|---|---|
| `address_id` | integer | PK | yes |  |  | 0 | 1003 |
| `address` | text |  | yes |  |  | 0 | 1000 |
| `address2` | text |  |  |  |  | 4 | 1 |
| `district` | text |  | yes |  |  | 0 | 378 |
| `city_id` | integer |  | yes |  |  | 0 | 599 |
| `postal_code` | text |  |  |  |  | 0 | 994 |
| `phone` | text |  | yes |  |  | 0 | 1002 |
| `last_update` | timestamp with time zone |  | yes |  |  | 0 | 1003 |

*references (code)* is the table the application model's code says a column points to; *Keys and references* below lists the constraints the database declares, then the references inferred from code and data. Counts come from the profile; no value is ever shown.

## Keys and references

**Declared — references**

| table | columns | on delete |
|---|---|---|
| [CITY](../../../source/data-model/other/city.md) | address.city_id → city.city_id | RESTRICT |

**Declared — referenced by**

| table | columns | on delete |
|---|---|---|
| [CUSTOMER](../../../source/data-model/other/customer.md) | customer.address_id → address.address_id | RESTRICT |
| [STAFF](../../../source/data-model/other/staff.md) | staff.address_id → address.address_id | RESTRICT |
| [STORE](../../../source/data-model/other/store.md) | store.address_id → address.address_id | RESTRICT |

```mermaid
erDiagram
  ADDRESS ||--o{ CUSTOMER : ""
  ADDRESS ||--o{ STAFF : ""
  ADDRESS ||--o{ STORE : ""
  CITY ||--o{ ADDRESS : ""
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
| routine | `sales_by_store` | read |  |  |
| routine | `staff_list` | read |  |  |

## Notes

<!-- ekos:manual id="table.address.notes" -->
_Business notes about this table._
<!-- /ekos:manual -->
