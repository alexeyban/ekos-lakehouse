---
title: "Document flow 1"
order: 6
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.827d8d
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Document flow 1

Document flow 1: how one document leads to the next, from rental (`rental`) to payment (`payment`), step by step, and the marts that measure it. EKOS found this flow in the references between tables that record events; a person can give it a name.

**The chain:** Rental (`rental`) → Payment (`payment`)

```mermaid
flowchart LR
  RENTAL["Rental"]
  PAYMENT["Payment"]
  RENTAL --> PAYMENT
```

## Steps

1. **Rental** (`rental`): where the flow starts. Each one names its [customer](../../guide/entities/customer.md), [inventory](../../guide/entities/inventory.md) and [staff](../../guide/entities/staff.md). [More about it](../../guide/entities/rental.md).
2. **Payment** (`payment`): created from the rental it refers to (`rental_id`). Each one names its [customer](../../guide/entities/customer.md) and [staff](../../guide/entities/staff.md). [More about it](../../guide/entities/payment.md).

## Measured by

The mart(s) [gold__rentals_by_customer_month](../../target/gold/marts/rentals_by_customer_month.md), [gold__revenue_by_customer_month](../../target/gold/marts/revenue_by_customer_month.md) read tables of this flow.
