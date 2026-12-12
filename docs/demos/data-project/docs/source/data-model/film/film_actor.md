---
title: "FILM_ACTOR"
order: 1
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.e3eeed
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# FILM_ACTOR

Area [FILM](../../../source/data-model/film/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 5462 row(s) when profiled

## What a row is

5462 row(s) when profiled.


## Columns

| column | type | key | not null | business name | references (code) | nulls | distinct |
|---|---|---|---|---|---|---|---|
| `actor_id` | integer | PK | yes |  |  | 0 | 200 |
| `film_id` | integer | PK | yes |  |  | 0 | 997 |
| `last_update` | timestamp with time zone |  | yes |  |  | 0 | 5462 |

*references (code)* is the table the application model's code says a column points to; *Keys and references* below lists the constraints the database declares, then the references inferred from code and data. Counts come from the profile; no value is ever shown.

## Keys and references

**Declared — references**

| table | columns | on delete |
|---|---|---|
| [ACTOR](../../../source/data-model/other/actor.md) | film_actor.actor_id → actor.actor_id | RESTRICT |
| [FILM](../../../source/data-model/other/film.md) | film_actor.film_id → film.film_id | RESTRICT |

**Declared — referenced by**

_None._

```mermaid
erDiagram
  ACTOR ||--o{ FILM_ACTOR : ""
  FILM ||--o{ FILM_ACTOR : ""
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

## Notes

<!-- ekos:manual id="table.film_actor.notes" -->
_Business notes about this table._
<!-- /ekos:manual -->
