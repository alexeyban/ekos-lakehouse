---
title: "Actor (actor)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.d1ab88
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Actor (actor)

Actor (`actor`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/actor.md#what-it-is" facts="ffa6d357f825c395" status="template" -->
One row is one actor, identified by `actor_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 1 of 4 columns; every column is on the [reference page](../../source/data-model/other/actor.md).

| group | field | column | meaning |
|---|---|---|---|
| identity |  | `actor_id` |  |

## Relationships

1 table(s) point to it, among them film actor.

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.actor` (full load), conformed in silver as [public__actor](../../target/silver/tables/public__actor.md) ([how it is built](../../target/transformations/TR-003-public__actor.md)). No gold mart reads it yet.

## Watch out

Columns that may hold personal data: `first_name` may hold personal data (person name); `last_name` may hold personal data (person name). Masking is decided per column in the lakehouse settings.

<details><summary>For engineers</summary>

Physical name `actor`; 4 column(s), 0 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/other/actor.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.actor.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
