---
title: "Language (language)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.159b90
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Language (language)

Language (`language`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/language.md#what-it-is" facts="a5a3247c1dd5e3f1" status="template" -->
One row is one language, identified by `language_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 2 of 3 columns; every column is on the [reference page](../../source/data-model/other/language.md).

| group | field | column | meaning |
|---|---|---|---|
| identity |  | `language_id` |  |
| identity |  | `name` |  |

## Relationships

1 table(s) point to it, among them film.

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.language` (full load), conformed in silver as [public__language](../../target/silver/tables/public__language.md) ([how it is built](../../target/transformations/TR-014-public__language.md)). No gold mart reads it yet.

## Watch out

No column is named like personal data.

<details><summary>For engineers</summary>

Physical name `language`; 3 column(s), 0 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/other/language.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.language.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
