---
title: "FILM_CATEGORY"
order: 2
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.c4cf00
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# FILM_CATEGORY

Area [FILM](../../../source/data-model/film/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 2367 row(s) when profiled

## What a row is

2367 row(s) when profiled.

## Columns

3 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

| column | type | key | required | notes |
|---|---|---|---|---|
| `film_id` | integer | PK → [FILM](../../../source/data-model/other/film.md) | yes | 0 null(s), 1000 distinct when profiled |
| `category_id` | integer | PK → [CATEGORY](../../../source/data-model/other/category.md) | yes | 0 null(s), 16 distinct when profiled |
| `last_update` | timestamp with time zone |  | yes | default `now()`; 0 null(s), 2367 distinct when profiled |

## Keys and references

**Declared — references**

| table | columns | on delete |
|---|---|---|
| [CATEGORY](../../../source/data-model/other/category.md) | film_category.category_id → category.category_id | RESTRICT |
| [FILM](../../../source/data-model/other/film.md) | film_category.film_id → film.film_id | RESTRICT |

**Declared — referenced by**

_None._

```mermaid
erDiagram
  CATEGORY ||--o{ FILM_CATEGORY : ""
  FILM ||--o{ FILM_CATEGORY : ""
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
| routine | `actor_info` | read |
| routine | `film_list` | read |
| routine | `nicer_but_slower_film_list` | read |
| routine | `rental_by_category` | read |
| routine | `sales_by_film_category` | read |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="table.film_category.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
