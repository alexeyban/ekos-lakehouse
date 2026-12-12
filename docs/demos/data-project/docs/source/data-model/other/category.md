---
title: "CATEGORY"
order: 3
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.9a7544
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# CATEGORY

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 16 row(s) when profiled

## What a row is

16 row(s) when profiled.


## Columns

| column | type | key | not null | business name | references (code) | nulls | distinct |
|---|---|---|---|---|---|---|---|
| `category_id` | integer | PK | yes |  |  | 0 | 16 |
| `name` | text |  | yes |  |  | 0 | 16 |
| `last_update` | timestamp with time zone |  | yes |  |  | 0 | 16 |

*references (code)* is the table the application model's code says a column points to; *Keys and references* below lists the constraints the database declares, then the references inferred from code and data. Counts come from the profile; no value is ever shown.

## Keys and references

**Declared — references**

_None._

**Declared — referenced by**

| table | columns | on delete |
|---|---|---|
| [FILM_CATEGORY](../../../source/data-model/film/film_category.md) | film_category.category_id → category.category_id | RESTRICT |

```mermaid
erDiagram
  CATEGORY ||--o{ FILM_CATEGORY : ""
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
| routine | `actor_info` | read |  |  |
| routine | `film_list` | read |  |  |
| routine | `nicer_but_slower_film_list` | read |  |  |
| routine | `rental_by_category` | read |  |  |
| routine | `sales_by_film_category` | read |  |  |

## Notes

<!-- ekos:manual id="table.category.notes" -->
_Business notes about this table._
<!-- /ekos:manual -->
