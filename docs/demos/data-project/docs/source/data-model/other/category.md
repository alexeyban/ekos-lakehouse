---
title: "CATEGORY"
order: 3
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.a95fbb
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# CATEGORY

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 16 row(s) when profiled

## What a row is

16 row(s) when profiled.

## Columns

3 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

| column | type | key | required | notes |
|---|---|---|---|---|
| `category_id` | integer | PK | yes | default `nextval('category_category_id_seq'::regclass)`; 0 null(s), 16 distinct when profiled |
| `name` | text |  | yes | 0 null(s), 16 distinct when profiled |
| `last_update` | timestamp with time zone |  | yes | default `now()`; 0 null(s), 16 distinct when profiled |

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

| actor | name | declared |
|---|---|---|
| routine | `last_updated` | write |
| routine | `actor_info` | read |
| routine | `film_list` | read |
| routine | `nicer_but_slower_film_list` | read |
| routine | `rental_by_category` | read |
| routine | `sales_by_film_category` | read |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="table.category.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
