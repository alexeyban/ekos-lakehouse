---
title: "Staff (staff)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.d7516d
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Staff (staff)

Staff (`staff`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/staff.md#what-it-is" facts="05955eadfa509897" status="template" -->
One row is one staff, identified by `staff_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 3 of 11 columns; every column is on the [reference page](../../source/data-model/other/staff.md).

| group | column | meaning |
|---|---|---|
| identity | `staff_id` |  |
| refers to | `address_id` | → Address |
| refers to | `store_id` | → Store |

1 yes/no flags (`Y`/`N`, booleans in silver): `active`.

## Relationships

Each staff belongs to one [address](../../guide/entities/address.md) (`address_id`). Each staff belongs to one [store](../../guide/entities/store.md) (`store_id`). 2 table(s) point to it, among them payment, rental.

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.staff` (full load), conformed in silver as [public__staff](../../target/silver/tables/public__staff.md) ([how it is built](../../target/transformations/TR-017-public__staff.md)). No gold mart reads it yet.

## Watch out

Columns that may hold personal data: `first_name` may hold personal data (person name); `last_name` may hold personal data (person name); `address_id` may hold personal data (postal address); `email` may hold personal data (email); `password` may hold personal data (credential). Masking is decided per column in the lakehouse settings.

<details><summary>For engineers</summary>

Physical name `staff`; 11 column(s), 2 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/other/staff.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.staff.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
