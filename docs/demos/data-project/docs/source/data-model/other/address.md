---
title: "ADDRESS"
order: 2
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.b83b31
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# ADDRESS

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 1003 row(s) when profiled

## What a row is

1003 row(s) when profiled.

## Columns

8 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

| column | type | key | required | notes |
|---|---|---|---|---|
| `address_id` | integer | PK | yes | ⚠️ may hold personal data (postal address); default `nextval('address_address_id_seq'::regclass)`; 0 null(s), 1003 distinct when profiled |
| `address` | text |  | yes | ⚠️ may hold personal data (postal address); 0 null(s), 1000 distinct when profiled |
| `address2` | text |  |  | ⚠️ may hold personal data (postal address); 4 null(s), 1 distinct when profiled |
| `district` | text |  | yes | 0 null(s), 378 distinct when profiled |
| `city_id` | integer | → [CITY](../../../source/data-model/other/city.md) | yes | 0 null(s), 599 distinct when profiled |
| `postal_code` | text |  |  | ⚠️ may hold personal data (postal address); 0 null(s), 994 distinct when profiled |
| `phone` | text |  | yes | ⚠️ may hold personal data (phone); 0 null(s), 1002 distinct when profiled |
| `last_update` | timestamp with time zone |  | yes | default `now()`; 0 null(s), 1003 distinct when profiled |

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

| actor | name | declared |
|---|---|---|
| routine | `last_updated` | write |
| routine | `customer_list` | read |
| routine | `sales_by_store` | read |
| routine | `staff_list` | read |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="table.address.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
