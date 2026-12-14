---
title: "Rental (rental)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.60fc48
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Rental (rental)

Rental (`rental`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/rental.md#what-it-is" facts="394ebacbf61ea91c" status="template" -->
One row is one rental, identified by `rental_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 6 of 8 columns; every column is on the [reference page](../../source/data-model/other/rental.md).

| group | column | meaning |
|---|---|---|
| identity | `rental_id` |  |
| refers to | `inventory_id` | → Inventory |
| refers to | `customer_id` | → Customer |
| refers to | `staff_id` | → Staff |
| dates | `rental_date` |  |
| dates | `return_date` |  |

## Relationships

Each rental belongs to one [customer](../../guide/entities/customer.md) (`customer_id`). Each rental belongs to one [inventory](../../guide/entities/inventory.md) (`inventory_id`). Each rental belongs to one [staff](../../guide/entities/staff.md) (`staff_id`). 1 table(s) point to it, among them payment.

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.rental` (incremental load), conformed in silver as [public__rental](../../target/silver/tables/public__rental.md) ([how it is built](../../target/transformations/TR-016-public__rental.md)). Read by the mart(s) [gold__rentals_by_customer_month](../../target/gold/marts/rentals_by_customer_month.md).

## Watch out

No column is named like personal data.

<details><summary>For engineers</summary>

Physical name `rental`; 8 column(s), 3 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/other/rental.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.rental.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
