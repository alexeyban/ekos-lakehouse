---
title: "Source-to-target mapping: silver → gold"
order: 54
ekos_generated: true
doc_id: PR-STM
purpose: "One row per target column - source, expression, type conversion, defaults, null handling, rules."
owner: "Data Engineer"
status: generated
version: 1.02c73d
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Source-to-target mapping: silver → gold

Every gold column, parsed from the mart SQL. Rule ids: [requirements and constraints](../../business/requirements.md), [business rules](../../business/business-rules.md).

| Target column | Source column | Expression | Type (source → target) | Default | Null handling | DQ tests | Rules |
|---|---|---|---|---|---|---|---|
| [gold__rentals_by_customer_month.customer](../../target/gold/marts/rentals_by_customer_month.md) | `public__customer.customer_id` | `"customer"."customer_id"` | `integer` (same) | — | kept as is | — | BR-003, BR-005, CON-001 |
| [gold__rentals_by_customer_month.customer_email](../../target/gold/marts/rentals_by_customer_month.md) | `public__customer.email` | `"customer"."email"` | `varchar` (same) | — | kept as is | — | BR-004, BR-005 |
| [gold__rentals_by_customer_month.month](../../target/gold/marts/rentals_by_customer_month.md) | `public__rental.rental_date` | `DATE_TRUNC('MONTH', "rental"."rental_date")` | `timestamp(6) with time zone` (same) | — | kept as is | — | BR-005, BR-006, CON-001 |
| [gold__rentals_by_customer_month.rentals](../../target/gold/marts/rentals_by_customer_month.md) | `public__rental.rental_id` | `COUNT("rental"."rental_id")` | `integer` (same) | — | kept as is | — | BR-005, BR-007 |
| [gold__revenue_by_customer_month.customer](../../target/gold/marts/revenue_by_customer_month.md) | `public__payment.customer_id` | `"payment"."customer_id"` | `integer` (same) | — | kept as is | — | BR-008, CON-002 |
| [gold__revenue_by_customer_month.month](../../target/gold/marts/revenue_by_customer_month.md) | `public__payment.payment_date` | `DATE_TRUNC('MONTH', "payment"."payment_date")` | `timestamp(6) with time zone` (same) | — | kept as is | — | BR-009, CON-002 |
| [gold__revenue_by_customer_month.payments](../../target/gold/marts/revenue_by_customer_month.md) | `public__payment.payment_id` | `COUNT("payment"."payment_id")` | `integer` (same) | — | kept as is | — | BR-010 |
| [gold__revenue_by_customer_month.revenue](../../target/gold/marts/revenue_by_customer_month.md) | `public__payment.amount` | `SUM("payment"."amount")` | `decimal(5,2)` (same) | — | kept as is | — | BR-011 |
