---
title: "FILM_EMBEDDING"
order: 3
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.bf9c42
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# FILM_EMBEDDING

Area [FILM](../../../source/data-model/film/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 1000 row(s) when profiled

## What a row is

1000 row(s) when profiled.


## Columns

| column | type | key | not null | business name | references (code) | nulls | distinct |
|---|---|---|---|---|---|---|---|
| `film_id` | integer | PK | yes |  |  | 0 | 1000 |
| `embedding` | vector(20) |  | yes |  |  | 0 | 1000 |
| `last_update` | timestamp with time zone |  | yes |  |  | 0 | 1000 |

*references (code)* is the table the application model's code says a column points to; *Keys and references* below lists the constraints the database declares, then the references inferred from code and data. Counts come from the profile; no value is ever shown.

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

## Notes

<!-- ekos:manual id="table.film_embedding.notes" -->
_Business notes about this table._
<!-- /ekos:manual -->
