---
title: "CITY"
order: 4
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.76a3eb
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# CITY

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 600 row(s) when profiled

## What a row is

600 row(s) when profiled.


## Columns

| column | type | key | not null | business name | references (code) | nulls | distinct |
|---|---|---|---|---|---|---|---|
| `city_id` | integer | PK | yes |  |  | 0 | 600 |
| `city` | text |  | yes |  |  | 0 | 599 |
| `country_id` | integer |  | yes |  |  | 0 | 109 |
| `last_update` | timestamp with time zone |  | yes |  |  | 0 | 600 |

*references (code)* is the table the application model's code says a column points to; *Keys and references* below lists the constraints the database declares, then the references inferred from code and data. Counts come from the profile; no value is ever shown.

## Keys and references

**Declared — references**

| table | columns | on delete |
|---|---|---|
| [COUNTRY](../../../source/data-model/other/country.md) | city.country_id → country.country_id | RESTRICT |

**Declared — referenced by**

| table | columns | on delete |
|---|---|---|
| [ADDRESS](../../../source/data-model/other/address.md) | address.city_id → city.city_id | RESTRICT |

```mermaid
erDiagram
  CITY ||--o{ ADDRESS : ""
  COUNTRY ||--o{ CITY : ""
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

<!-- ekos:manual id="table.city.notes" -->
_Business notes about this table._
<!-- /ekos:manual -->
