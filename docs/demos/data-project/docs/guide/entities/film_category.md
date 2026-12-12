---
title: "Film category (film_category)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.6ca648
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Film category (film_category)

Film category (`film_category`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/film_category.md#what-it-is" facts="f99ce1a1c3d29464" status="template" -->
One row per combination of `film_id`, `category_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 2 of 3 columns; every column is on the [reference page](../../source/data-model/film/film_category.md).

| group | field | column | meaning |
|---|---|---|---|
| identity |  | `film_id` | → Film |
| identity |  | `category_id` | → Category |

## Relationships

Each film category belongs to one [category](../../guide/entities/category.md) (`category_id`). Each film category belongs to one [film](../../guide/entities/film.md) (`film_id`).

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.film_category` (full load), conformed in silver as [public__film_category](../../target/silver/tables/public__film_category.md) ([how it is built](../../target/transformations/TR-011-public__film_category.md)). No gold mart reads it yet.

## Watch out

No column is named like personal data.

<details><summary>For engineers</summary>

Physical name `film_category`; 3 column(s), 2 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/film/film_category.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.film_category.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
