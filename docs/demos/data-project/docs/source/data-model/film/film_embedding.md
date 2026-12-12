---
title: "FILM_EMBEDDING"
order: 3
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.61ad6a
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# FILM_EMBEDDING

Area [FILM](../../../source/data-model/film/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 1000 row(s) when profiled

## What a row is

1000 row(s) when profiled.

## Columns

3 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

| column | type | key | required | notes |
|---|---|---|---|---|
| `film_id` | integer | PK → [FILM](../../../source/data-model/other/film.md) | yes | 0 null(s), 1000 distinct when profiled |
| `embedding` | vector(20) |  | yes | 0 null(s), 1000 distinct when profiled |
| `last_update` | timestamp with time zone |  | yes | default `now()`; 0 null(s), 1000 distinct when profiled |

## Keys and references

**Declared — references**

| table | columns | on delete |
|---|---|---|
| [FILM](../../../source/data-model/other/film.md) | film_embedding.film_id → film.film_id | CASCADE |

**Declared — referenced by**

_None._

```mermaid
erDiagram
  FILM ||--o{ FILM_EMBEDDING : ""
```

## How it changes

- updates: **no_updated_column**
- deletes: **deleted_by_cascade**
- change log: **unknown**
- evidence: 1 citation(s)
- status: **hypothesis**

## Writers and readers

_Declared by code only: no usage statistics were read for this source, so a writer outside the code would not show here._

| actor | name | declared | observed | window |
|---|---|---|---|---|
| routine | `last_updated` | write |  |  |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="table.film_embedding.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
