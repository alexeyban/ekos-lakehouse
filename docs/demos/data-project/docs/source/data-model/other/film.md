---
title: "FILM"
order: 7
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.8ac167
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# FILM

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 1000 row(s) when profiled

## What a row is

1000 row(s) when profiled.


## Columns

15 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

| column | type | key | required | notes |
|---|---|---|---|---|
| `film_id` | integer | PK | yes | default `nextval('film_film_id_seq'::regclass)`; 0 null(s), 1000 distinct when profiled |
| `title` | text |  | yes | 0 null(s), 1000 distinct when profiled |
| `description` | text |  |  | 0 null(s), 1000 distinct when profiled |
| `release_year` | year |  |  | 0 null(s), 19 distinct when profiled |
| `language_id` | integer | → [LANGUAGE](../../../source/data-model/other/language.md) | yes | 0 null(s), 6 distinct when profiled |
| `original_language_id` | integer | → [LANGUAGE](../../../source/data-model/other/language.md) |  |  |
| `rental_duration` | smallint |  | yes | default `3`; 0 null(s), 5 distinct when profiled |
| `rental_rate` | numeric(4,2) |  | yes | default `4.99`; 0 null(s), 3 distinct when profiled |
| `length` | smallint |  |  | 0 null(s), 140 distinct when profiled |
| `replacement_cost` | numeric(5,2) |  | yes | default `19.99`; 0 null(s), 21 distinct when profiled |
| `rating` | mpaa_rating |  |  | default `'G'::mpaa_rating`; 0 null(s), 5 distinct when profiled |
| `last_update` | timestamp with time zone |  | yes | default `now()`; 0 null(s), 1000 distinct when profiled |
| `special_features` | text[] |  |  | 0 null(s), 15 distinct when profiled |
| `fulltext` | tsvector |  | yes | 0 null(s), 1000 distinct when profiled |
| `length_hours` | numeric(4,2) |  |  | default `round(((length)::numeric / 60.0), 2)` |

values is given for 1 of 15 rows only: `rating` (one of `G`, `PG`, `PG-13`, `R`, `NC-17`).

## Keys and references

**Declared — references**

| table | columns | on delete |
|---|---|---|
| [LANGUAGE](../../../source/data-model/other/language.md) | film.original_language_id → language.language_id | RESTRICT |
| [LANGUAGE](../../../source/data-model/other/language.md) | film.language_id → language.language_id | RESTRICT |

**Declared — referenced by**

| table | columns | on delete |
|---|---|---|
| [FILM_ACTOR](../../../source/data-model/film/film_actor.md) | film_actor.film_id → film.film_id | RESTRICT |
| [FILM_CATEGORY](../../../source/data-model/film/film_category.md) | film_category.film_id → film.film_id | RESTRICT |
| [FILM_EMBEDDING](../../../source/data-model/film/film_embedding.md) | film_embedding.film_id → film.film_id | CASCADE |
| [INVENTORY](../../../source/data-model/other/inventory.md) | inventory.film_id → film.film_id | RESTRICT |

```mermaid
erDiagram
  FILM ||--o{ FILM_ACTOR : ""
  FILM ||--o{ FILM_CATEGORY : ""
  FILM ||--o{ FILM_EMBEDDING : ""
  FILM ||--o{ INVENTORY : ""
  LANGUAGE ||--o{ FILM : ""
```

## Codes

The values the application's code or the database's enum types name for 1 coded column(s), each with its label where one is recorded. No value is read from a row.

| column | value |
|---|---|
| `rating` | `G` |
| `rating` | `PG` |
| `rating` | `PG-13` |
| `rating` | `R` |
| `rating` | `NC-17` |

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
| routine | `film_fulltext_trigger` | write |
| routine | `last_updated` | write |
| routine | `actor_info` | read |
| routine | `film_list` | read |
| routine | `nicer_but_slower_film_list` | read |
| routine | [public.get_customer_balance](../../../source/logic/public.get_customer_balance.md) | read |
| routine | `rental_by_category` | read |
| routine | `sales_by_film_category` | read |

## Notes

<!-- ekos:manual id="table.film.notes" -->
The store charges `film.rental_rate` per rental period (`film.rental_duration` days); late fees come from `film.replacement_cost`.
<!-- /ekos:manual -->
