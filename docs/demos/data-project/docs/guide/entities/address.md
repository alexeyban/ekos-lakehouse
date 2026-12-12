---
title: "Address (address)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.aac70b
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Address (address)

Address (`address`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/address.md#what-it-is" facts="9d25cbddcca79b47" status="template" -->
One row is one address, identified by `address_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 2 of 8 columns; every column is on the [reference page](../../source/data-model/other/address.md).

| group | field | column | meaning |
|---|---|---|---|
| identity |  | `address_id` |  |
| refers to |  | `city_id` | → City |

## Relationships

Each address belongs to one [city](../../guide/entities/city.md) (`city_id`). 3 table(s) point to it, among them customer, staff, store.

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.address` (full load), conformed in silver as [public__address](../../target/silver/tables/public__address.md) ([how it is built](../../target/transformations/TR-004-public__address.md)). No gold mart reads it yet.

## Watch out

Columns that may hold personal data: `address_id` may hold personal data (postal address); `address` may hold personal data (postal address); `address2` may hold personal data (postal address); `postal_code` may hold personal data (postal address); `phone` may hold personal data (phone). Masking is decided per column in the lakehouse settings.

<details><summary>For engineers</summary>

Physical name `address`; 8 column(s), 1 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/other/address.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.address.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
