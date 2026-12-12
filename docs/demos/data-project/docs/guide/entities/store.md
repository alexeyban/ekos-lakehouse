---
title: "Store (store)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.0da640
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Store (store)

Store (`store`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/store.md#what-it-is" facts="9e58678c61dbf725" status="template" -->
One row is one store, identified by `store_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 2 of 4 columns; every column is on the [reference page](../../source/data-model/other/store.md).

| group | field | column | meaning |
|---|---|---|---|
| identity |  | `store_id` |  |
| refers to |  | `address_id` | → Address |

## Relationships

Each store belongs to one [address](../../guide/entities/address.md) (`address_id`). 3 table(s) point to it, among them customer, inventory, staff.

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.store` (full load), conformed in silver as [public__store](../../target/silver/tables/public__store.md) ([how it is built](../../target/transformations/TR-018-public__store.md)). No gold mart reads it yet.

## Watch out

Columns that may hold personal data: `address_id` may hold personal data (postal address). Masking is decided per column in the lakehouse settings.

<details><summary>For engineers</summary>

Physical name `store`; 4 column(s), 1 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/other/store.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.store.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
