---
title: "public.rewards_report()"
order: 8
ekos_generated: true
ekos_estate_version: 5
doc_id: SRC-LOGIC
purpose: "Routines, views and triggers of the source and what they read and write."
owner: "Data Architect"
status: generated
version: 2.27998f
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# public.rewards_report()

A plpgsql function of the source database: it reads 1 table(s) and writes none, returns `SETOF customer`. Below: where it is defined, the tables it uses and its statements in order.

- defined in: `postgres://pagila/public/function/rewards_report(min_monthly_purchases integer, min_dollar_amount_purchased numeric)`
- language: plpgsql · fidelity: statements · statements recovered: 15
- arguments: `min_monthly_purchases integer, min_dollar_amount_purchased numeric`
- returns: `SETOF customer`

**Reads:** `TMPCUSTOMER`

## Statements

| line | statement | condition |
|---|---|---|
| 14 | `if` | `min_monthly_purchases = 0` |
| 15 | · `raise` |  |
| 17 | `if` | `min_dollar_amount_purchased = 0.00` |
| 18 | · `raise` |  |
| 21 | `assign` |  |
| 22 | `assign` |  |
| 23 | `assign` |  |
| 28 | `sql` |  |
| 34 | `assign` |  |
| 42 | `dynamic_execute` |  |
| 48 | `loop` |  |
| 49 | · `return` |  |
| 53 | `assign` |  |
| 54 | `dynamic_execute` |  |
| 56 | `return` |  |

reads is given for 1 of 15 rows only: 28 (tmpcustomer).

