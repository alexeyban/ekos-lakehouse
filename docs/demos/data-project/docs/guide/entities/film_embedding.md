---
title: "Film embedding (film_embedding)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.6e439c
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Film embedding (film_embedding)

Film embedding (`film_embedding`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/film_embedding.md#what-it-is" facts="1e39d135275a40c2" status="template" -->
One row is one film embedding, identified by `film_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 1 of 3 columns; every column is on the [reference page](../../source/data-model/film/film_embedding.md).

| group | field | column | meaning |
|---|---|---|---|
| identity |  | `film_id` | → Film |

## Relationships

Each film embedding belongs to one [film](../../guide/entities/film.md) (`film_id`).

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.film_embedding` (full load), conformed in silver as [public__film_embedding](../../target/silver/tables/public__film_embedding.md) ([how it is built](../../target/transformations/TR-012-public__film_embedding.md)). No gold mart reads it yet.

## Watch out

No column is named like personal data.

<details><summary>For engineers</summary>

Physical name `film_embedding`; 3 column(s), 1 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/film/film_embedding.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.film_embedding.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
