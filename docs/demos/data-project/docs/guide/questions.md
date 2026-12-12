---
title: "Questions the data answers"
order: 3
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.e99c1d
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Questions the data answers

The business questions the 2 gold mart(s) answer, each with the mart that answers it and the source tables it reads. Ask a new question by describing a mart; the pipeline drafts it.

## How many films each customer rented per month (returned rentals only)

Answered by the mart [gold__rentals_by_customer_month](../target/gold/marts/rentals_by_customer_month.md), one row per customer and month. It reads [customer](../guide/entities/customer.md), [rental](../guide/entities/rental.md).

## What each customer paid per month

Answered by the mart [gold__revenue_by_customer_month](../target/gold/marts/revenue_by_customer_month.md), one row per customer and month. It reads [payment](../guide/entities/payment.md).

