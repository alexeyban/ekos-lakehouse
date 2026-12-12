---
title: "Country (country)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.0992a8
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Country (country)

Country (`country`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/country.md#what-it-is" facts="9e7e3fb94ac9b3bf" status="template" -->
One row is one country, identified by `country_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 1 of 3 columns; every column is on the [reference page](../../source/data-model/other/country.md).

| group | field | column | meaning |
|---|---|---|---|
| identity |  | `country_id` |  |

## Relationships

1 table(s) point to it, among them city.

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.country` (full load), conformed in silver as [public__country](../../target/silver/tables/public__country.md) ([how it is built](../../target/transformations/TR-007-public__country.md)). No gold mart reads it yet.

## Watch out

No column is named like personal data.

<details><summary>For engineers</summary>

Physical name `country`; 3 column(s), 0 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/other/country.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.country.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
