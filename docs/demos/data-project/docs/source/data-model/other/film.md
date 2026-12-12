---
title: "FILM"
order: 7
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.616440
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# FILM

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 1000 row(s) when profiled

## What a row is

1000 row(s) when profiled.


## Columns

| column | type | key | not null | business name | references (code) | nulls | distinct |
|---|---|---|---|---|---|---|---|
| `film_id` | integer | PK | yes |  |  | 0 | 1000 |
| `title` | text |  | yes |  |  | 0 | 1000 |
| `description` | text |  |  |  |  | 0 | 1000 |
| `release_year` | year |  |  |  |  | 0 | 19 |
| `language_id` | integer |  | yes |  |  | 0 | 6 |
| `original_language_id` | integer |  |  |  |  | 1000 |  |
| `rental_duration` | smallint |  | yes |  |  | 0 | 5 |
| `rental_rate` | numeric(4,2) |  | yes |  |  | 0 | 3 |
| `length` | smallint |  |  |  |  | 0 | 140 |
| `replacement_cost` | numeric(5,2) |  | yes |  |  | 0 | 21 |
| `rating` | mpaa_rating |  |  |  |  | 0 | 5 |
| `last_update` | timestamp with time zone |  | yes |  |  | 0 | 1000 |
| `special_features` | text[] |  |  |  |  | 0 | 15 |
| `fulltext` | tsvector |  | yes |  |  | 0 | 1000 |
| `length_hours` | numeric(4,2) |  |  |  |  |  |  |

*references (code)* is the table the application model's code says a column points to; *Keys and references* below lists the constraints the database declares, then the references inferred from code and data. Counts come from the profile; no value is ever shown.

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
| routine | `film_fulltext_trigger` | write |  |  |
| routine | `last_updated` | write |  |  |
| routine | `actor_info` | read |  |  |
| routine | `film_list` | read |  |  |
| routine | `nicer_but_slower_film_list` | read |  |  |
| routine | [public.get_customer_balance](../../../source/logic/public.get_customer_balance.md) | read |  |  |
| routine | `rental_by_category` | read |  |  |
| routine | `sales_by_film_category` | read |  |  |

## Notes

<!-- ekos:manual id="table.film.notes" -->
The store charges `film.rental_rate` per rental period (`film.rental_duration` days); late fees come from `film.replacement_cost`.
<!-- /ekos:manual -->
