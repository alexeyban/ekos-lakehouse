---
title: "City (city)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.9d8a38
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# City (city)

City (`city`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/city.md#what-it-is" facts="a781d8a1edefb561" status="template" -->
One row is one city, identified by `city_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 2 of 4 columns; every column is on the [reference page](../../source/data-model/other/city.md).

| group | field | column | meaning |
|---|---|---|---|
| identity |  | `city_id` |  |
| refers to |  | `country_id` | → Country |

## Relationships

Each city belongs to one [country](../../guide/entities/country.md) (`country_id`). 1 table(s) point to it, among them address.

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.city` (full load), conformed in silver as [public__city](../../target/silver/tables/public__city.md) ([how it is built](../../target/transformations/TR-006-public__city.md)). No gold mart reads it yet.

## Watch out

No column is named like personal data.

<details><summary>For engineers</summary>

Physical name `city`; 4 column(s), 1 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/other/city.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.city.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
