---
title: "Film (film)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.01c9aa
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Film (film)

Film (`film`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/film.md#what-it-is" facts="f5603617afa0c51e" status="template" -->
One row is one film, identified by `film_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 6 of 15 columns; every column is on the [reference page](../../source/data-model/other/film.md).

| group | column | meaning |
|---|---|---|
| identity | `film_id` |  |
| refers to | `language_id` | → Language |
| refers to | `original_language_id` | → Language |
| money | `rental_rate` |  |
| money | `replacement_cost` |  |
| codes | `rating` | one of `G`, `PG`, `PG-13`, `R`, and 1 more |

## Relationships

Each film refers to a [language](../../guide/entities/language.md) in 2 roles (`language_id`, `original_language_id`). 4 table(s) point to it, among them film actor, film category, film embedding, inventory.

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.film` (full load), conformed in silver as [public__film](../../target/silver/tables/public__film.md) ([how it is built](../../target/transformations/TR-009-public__film.md)). No gold mart reads it yet.

## Watch out

No column is named like personal data.

<details><summary>For engineers</summary>

Physical name `film`; 15 column(s), 2 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/other/film.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.film.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
