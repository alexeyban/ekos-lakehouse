---
title: "Source-to-target mapping: gold back to source"
order: 55
ekos_generated: true
doc_id: PR-STM
purpose: "One row per target column - source, expression, type conversion, defaults, null handling, rules."
owner: "Data Engineer"
status: generated
version: 2.4bfe16
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Source-to-target mapping: gold back to source

Every gold column back to the source columns it derives from, with the transform at each layer. Rule ids: [requirements and constraints](../../business/requirements.md), [business rules](../../business/business-rules.md).

| Gold column | Source column | Transform chain (bronze → silver → gold) | Type (source → gold) | Rules |
|---|---|---|---|---|
| [rentals_by_customer_month.customer](../../target/gold/marts/rentals_by_customer_month.md) | [public.customer.customer_id](../../source/data-model/other/customer.md) | pass-through → pass-through → `"customer"."customer_id"` | `integer` (same) | BR-003, BR-005, CON-001 |
| [rentals_by_customer_month.customer_email](../../target/gold/marts/rentals_by_customer_month.md) | [public.customer.email](../../source/data-model/other/customer.md) | pass-through → pass-through → `"customer"."email"` | `text` → `varchar` | BR-004, BR-005 |
| [rentals_by_customer_month.month](../../target/gold/marts/rentals_by_customer_month.md) | [public.rental.rental_date](../../source/data-model/other/rental.md) | `CAST("rental_date" AS timestamp(6) with time zone)` → pass-through → `DATE_TRUNC('MONTH', "rental"."rental_date")` | `timestamp with time zone` → `timestamp(6) with time zone` | BR-005, BR-006, CON-001 |
| [rentals_by_customer_month.rentals](../../target/gold/marts/rentals_by_customer_month.md) | [public.rental.rental_id](../../source/data-model/other/rental.md) | pass-through → pass-through → `COUNT("rental"."rental_id")` | `integer` (same) | BR-005, BR-007 |
| [revenue_by_customer_month.customer](../../target/gold/marts/revenue_by_customer_month.md) | [public.payment.customer_id](../../source/data-model/other/payment.md) | pass-through → pass-through → `"payment"."customer_id"` | `integer` (same) | BR-008, CON-002 |
| [revenue_by_customer_month.month](../../target/gold/marts/revenue_by_customer_month.md) | [public.payment.payment_date](../../source/data-model/other/payment.md) | `CAST("payment_date" AS timestamp(6) with time zone)` → pass-through → `DATE_TRUNC('MONTH', "payment"."payment_date")` | `timestamp with time zone` → `timestamp(6) with time zone` | BR-009, CON-002 |
| [revenue_by_customer_month.payments](../../target/gold/marts/revenue_by_customer_month.md) | [public.payment.payment_id](../../source/data-model/other/payment.md) | pass-through → pass-through → `COUNT("payment"."payment_id")` | `integer` (same) | BR-010 |
| [revenue_by_customer_month.revenue](../../target/gold/marts/revenue_by_customer_month.md) | [public.payment.amount](../../source/data-model/other/payment.md) | pass-through → pass-through → `SUM("payment"."amount")` | `numeric(5,2)` → `decimal(5,2)` | BR-011 |
