---
title: "Payment (payment)"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.9f6c4e
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Payment (payment)

Payment (`payment`) is a core entity of this data: this page says what one row is, how it changes, which fields matter and where it goes in the lakehouse.

## What it is

<!-- ekos:narrated key="guide/entities/payment.md#what-it-is" facts="6f8f58b4ace8a748" status="template" -->
One row per combination of `payment_date`, `payment_id`.
<!-- /ekos:narrated -->

## Key fields

The fields a reader needs first, 6 of 7 columns; every column is on the [reference page](../../source/data-model/other/payment.md).

| group | column | meaning |
|---|---|---|
| identity | `payment_id` |  |
| identity | `payment_date` |  |
| refers to | `customer_id` | → Customer |
| refers to | `staff_id` | → Staff |
| refers to | `rental_id` | → Rental |
| money | `amount` |  |

## Relationships

Each payment belongs to one [customer](../../guide/entities/customer.md) (`customer_id`). Each payment belongs to one [rental](../../guide/entities/rental.md) (`rental_id`). Each payment belongs to one [staff](../../guide/entities/staff.md) (`staff_id`).

## In the lakehouse

Loaded into bronze as `iceberg.bronze_public.payment` (full load), conformed in silver as [public__payment](../../target/silver/tables/public__payment.md) ([how it is built](../../target/transformations/TR-015-public__payment.md)). Read by the mart(s) [gold__revenue_by_customer_month](../../target/gold/marts/revenue_by_customer_month.md).

## Watch out

No column is named like personal data.

<details><summary>For engineers</summary>

Physical name `payment`; 7 column(s), 0 declared reference(s). Every column, key, code and check: the [reference page](../../source/data-model/other/payment.md). The machine-readable copy is the twin's dataset for this table under `_model/datasets/`.

</details>

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="guide.entity.payment.notes" -->
<!-- Who owns this data, and the quirks a newcomer should know. -->
<!-- /ekos:manual -->
