---
title: "ACTOR"
order: 1
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.9cdc27
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# ACTOR

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 200 row(s) when profiled

## What a row is

200 row(s) when profiled.

## Columns

4 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

| column | type | key | required | notes |
|---|---|---|---|---|
| `actor_id` | integer | PK | yes | default `nextval('actor_actor_id_seq'::regclass)`; 0 null(s), 200 distinct when profiled |
| `first_name` | text |  | yes | ⚠️ may hold personal data (person name); 0 null(s), 128 distinct when profiled |
| `last_name` | text |  | yes | ⚠️ may hold personal data (person name); 0 null(s), 121 distinct when profiled |
| `last_update` | timestamp with time zone |  | yes | default `now()`; 0 null(s), 200 distinct when profiled |

## Keys and references

**Declared — references**

_None._

**Declared — referenced by**

| table | columns | on delete |
|---|---|---|
| [FILM_ACTOR](../../../source/data-model/film/film_actor.md) | film_actor.actor_id → actor.actor_id | RESTRICT |

```mermaid
erDiagram
  ACTOR ||--o{ FILM_ACTOR : ""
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

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="table.actor.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
