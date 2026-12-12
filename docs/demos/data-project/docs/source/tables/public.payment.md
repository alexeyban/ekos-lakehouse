---
title: "public.payment"
order: 112
ekos_generated: true
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.195f2f
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# public.payment

<!-- ekos:manual id="source-public.payment" -->
_Business meaning of this table, known quirks, data owner._
<!-- /ekos:manual -->

## Columns

| # | Column | Type | Null | Default | Key | References | Allowed values | PII candidate | Comment |
|---|---|---|---|---|---|---|---|---|---|
| 1 | `payment_id` | `integer` | NOT NULL | yes | PK |  |  |  |  |
| 2 | `customer_id` | `integer` | NOT NULL |  |  |  |  |  |  |
| 3 | `staff_id` | `integer` | NOT NULL |  |  |  |  |  |  |
| 4 | `rental_id` | `integer` | NOT NULL |  |  |  |  |  |  |
| 5 | `amount` | `numeric(5,2)` | NOT NULL |  |  |  |  |  |  |
| 6 | `payment_date` | `timestamp with time zone` | NOT NULL |  | PK |  |  |  |  |
| 7 | `uuid` | `uuid` | NOT NULL | yes |  |  |  |  |  |

## Relations

_None._

## Load into bronze

|  |  |
|---|---|
| Bronze table | `bronze_public.payment` |
| Mode | full |
| Hard deletes | replaced with the table |
| Evidence | about 51061 rows |
| Notes |  |

Last reconciliation: **✅ green** — control fired. [Details](../../quality/reconciliation.md)

## Downstream

Silver model: [public__payment](../../target/silver/tables/public__payment.md) · read by [gold__revenue_by_customer_month](../../target/gold/marts/revenue_by_customer_month.md)

| Column | Silver | Gold | Other models |
|---|---|---|---|
| `payment_id` | `public__payment.payment_id` | `gold__revenue_by_customer_month.payments` |  |
| `customer_id` | `public__payment.customer_id` | `gold__revenue_by_customer_month.customer` |  |
| `staff_id` | `public__payment.staff_id` |  |  |
| `rental_id` | `public__payment.rental_id` |  |  |
| `amount` | `public__payment.amount` | `gold__revenue_by_customer_month.revenue` |  |
| `payment_date` | `public__payment.payment_date` | `gold__revenue_by_customer_month.month` |  |
| `uuid` | `public__payment.uuid` |  |  |
