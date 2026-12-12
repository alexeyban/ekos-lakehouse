---
title: "Film actor (film_actor)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.c5e5b7
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Film actor (film_actor)

Film actor (`film_actor`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/film_actor.md#what-it-is" facts="aca8e9af47dfe95c" status="template" -->
One row per combination of `actor_id`, `film_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 2 of 3 columns; every column is on the [reference page](../../source/data-model/film/film_actor.md).

| group | field | column | meaning |
|---|---|---|---|
| identity |  | `actor_id` | → Actor |
| identity |  | `film_id` | → Film |

## Relationships

Each film actor belongs to one [actor](../../guide/entities/actor.md) (`actor_id`). Each film actor belongs to one [film](../../guide/entities/film.md) (`film_id`).

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.film_actor` (full load), conformed in silver as [public__film_actor](../../target/silver/tables/public__film_actor.md) ([how it is built](../../target/transformations/TR-010-public__film_actor.md)). No gold mart reads it yet.

## Watch out

No column is named like personal data.

<details><summary>For engineers</summary>

Physical name `film_actor`; 3 column(s), 2 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/film/film_actor.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.film_actor.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
