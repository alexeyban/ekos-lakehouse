---
title: "public.rewards_report()"
order: 8
ekos_generated: true
ekos_estate_version: 5
doc_id: SRC-LOGIC
purpose: "Routines, views and triggers of the source and what they read and write."
owner: "Data Architect"
status: generated
version: 1.80110b
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# public.rewards_report()

- defined in: `postgres://pagila/public/function/rewards_report(min_monthly_purchases integer, min_dollar_amount_purchased numeric)`
- language: plpgsql · fidelity: statements · statements recovered: 15 · unrecovered: 0
- arguments: `min_monthly_purchases integer, min_dollar_amount_purchased numeric`
- returns: `SETOF customer`

**Reads:** `TMPCUSTOMER`

## Statements

| line | statement | condition | reads | writes |
|---|---|---|---|---|
| 14 | `if` | `min_monthly_purchases = 0` |  |  |
| 15 | · `raise` |  |  |  |
| 17 | `if` | `min_dollar_amount_purchased = 0.00` |  |  |
| 18 | · `raise` |  |  |  |
| 21 | `assign` |  |  |  |
| 22 | `assign` |  |  |  |
| 23 | `assign` |  |  |  |
| 28 | `sql` |  | tmpcustomer |  |
| 34 | `assign` |  |  |  |
| 42 | `dynamic_execute` |  |  |  |
| 48 | `loop` |  |  |  |
| 49 | · `return` |  |  |  |
| 53 | `assign` |  |  |  |
| 54 | `dynamic_execute` |  |  |  |
| 56 | `return` |  |  |  |

