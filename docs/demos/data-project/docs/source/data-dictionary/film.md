---
title: "Data dictionary — FILM"
order: 1
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-DICT
purpose: "Every source column with its business name, meaning and allowed values."
owner: "Data Steward"
status: generated
version: 1.5cbe76
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Data dictionary — FILM

Every column of area **FILM**. Allowed values come from code lists, the application model's yes/no columns, check constraints and references; no value is ever read from a row.

| table | column | type | nullable | logical type | business name | description | allowed values |
|---|---|---|---|---|---|---|---|
| [FILM_ACTOR](../../source/data-model/film/film_actor.md) | `actor_id` | integer | no | identifier |  |  | → [ACTOR](../../source/data-model/other/actor.md) |
| [FILM_ACTOR](../../source/data-model/film/film_actor.md) | `film_id` | integer | no | identifier |  |  | → [FILM](../../source/data-model/other/film.md) |
| [FILM_ACTOR](../../source/data-model/film/film_actor.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
| [FILM_CATEGORY](../../source/data-model/film/film_category.md) | `film_id` | integer | no | identifier |  |  | → [FILM](../../source/data-model/other/film.md) |
| [FILM_CATEGORY](../../source/data-model/film/film_category.md) | `category_id` | integer | no | identifier |  |  | → [CATEGORY](../../source/data-model/other/category.md) |
| [FILM_CATEGORY](../../source/data-model/film/film_category.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
| [FILM_EMBEDDING](../../source/data-model/film/film_embedding.md) | `film_id` | integer | no | identifier |  |  | → [FILM](../../source/data-model/other/film.md) |
| [FILM_EMBEDDING](../../source/data-model/film/film_embedding.md) | `embedding` | vector(20) | no | other |  |  |  |
| [FILM_EMBEDDING](../../source/data-model/film/film_embedding.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
