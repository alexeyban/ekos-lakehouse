---
title: "Customer (customer)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.940ba0
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Customer (customer)

Customer (`customer`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/customer.md#what-it-is" facts="d22dc3a7d69e1bf5" status="template" -->
One row is one customer, identified by `customer_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 4 of 11 columns; every column is on the [reference page](../../source/data-model/other/customer.md).

| group | column | meaning |
|---|---|---|
| identity | `customer_id` |  |
| refers to | `store_id` | → Store |
| refers to | `address_id` | → Address |
| dates | `create_date` |  |

1 yes/no flags (`Y`/`N`, booleans in silver): `activebool`.

## Relationships

Each customer belongs to one [address](../../guide/entities/address.md) (`address_id`). Each customer belongs to one [store](../../guide/entities/store.md) (`store_id`). 2 table(s) point to it, among them payment, rental.

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.customer` (incremental load), conformed in silver as [public__customer](../../target/silver/tables/public__customer.md) ([how it is built](../../target/transformations/TR-008-public__customer.md)). Read by the mart(s) [gold__rentals_by_customer_month](../../target/gold/marts/rentals_by_customer_month.md).

## Watch out

Columns that may hold personal data: `first_name` may hold personal data (person name); `last_name` may hold personal data (person name); `email` may hold personal data (email); `address_id` may hold personal data (postal address). Masking is decided per column in the lakehouse settings.

<details><summary>For engineers</summary>

Physical name `customer`; 11 column(s), 2 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/other/customer.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.customer.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
