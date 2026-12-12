---
title: "CITY"
order: 4
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.7adcc4
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# CITY

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 600 row(s) when profiled

## What a row is

600 row(s) when profiled.

## Columns

4 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

| column | type | key | required | notes |
|---|---|---|---|---|
| `city_id` | integer | PK | yes | default `nextval('city_city_id_seq'::regclass)`; 0 null(s), 600 distinct when profiled |
| `city` | text |  | yes | 0 null(s), 599 distinct when profiled |
| `country_id` | integer | → [COUNTRY](../../../source/data-model/other/country.md) | yes | 0 null(s), 109 distinct when profiled |
| `last_update` | timestamp with time zone |  | yes | default `now()`; 0 null(s), 600 distinct when profiled |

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

| actor | name | declared |
|---|---|---|
| routine | `last_updated` | write |
| routine | `customer_list` | read |
| routine | `sales_by_store` | read |
| routine | `staff_list` | read |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="table.city.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
