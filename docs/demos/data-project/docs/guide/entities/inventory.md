---
title: "Inventory (inventory)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.51840f
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Inventory (inventory)

Inventory (`inventory`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/inventory.md#what-it-is" facts="fd179213b2955e0f" status="template" -->
One row is one inventory, identified by `inventory_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 3 of 4 columns; every column is on the [reference page](../../source/data-model/other/inventory.md).

| group | column | meaning |
|---|---|---|
| identity | `inventory_id` |  |
| refers to | `film_id` | → Film |
| refers to | `store_id` | → Store |

## Relationships

Each inventory belongs to one [film](../../guide/entities/film.md) (`film_id`). Each inventory belongs to one [store](../../guide/entities/store.md) (`store_id`). 1 table(s) point to it, among them rental.

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.inventory` (full load), conformed in silver as [public__inventory](../../target/silver/tables/public__inventory.md) ([how it is built](../../target/transformations/TR-013-public__inventory.md)). No gold mart reads it yet.

## Watch out

No column is named like personal data.

<details><summary>For engineers</summary>

Physical name `inventory`; 4 column(s), 2 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/other/inventory.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.inventory.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
