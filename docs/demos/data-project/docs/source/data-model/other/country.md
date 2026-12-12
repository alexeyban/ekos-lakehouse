---
title: "COUNTRY"
order: 5
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.5db965
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# COUNTRY

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 109 row(s) when profiled

## What a row is

109 row(s) when profiled.

## Columns

3 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

| column | type | key | required | notes |
|---|---|---|---|---|
| `country_id` | integer | PK | yes | default `nextval('country_country_id_seq'::regclass)`; 0 null(s), 109 distinct when profiled |
| `country` | text |  | yes | 0 null(s), 109 distinct when profiled |
| `last_update` | timestamp with time zone |  | yes | default `now()`; 0 null(s), 109 distinct when profiled |

## Keys and references

**Declared — references**

_None._

**Declared — referenced by**

| table | columns | on delete |
|---|---|---|
| [CITY](../../../source/data-model/other/city.md) | city.country_id → country.country_id | RESTRICT |

```mermaid
erDiagram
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
<!-- ekos:manual id="table.country.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
