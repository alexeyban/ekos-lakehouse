---
title: "public.get_customer_balance()"
order: 3
ekos_generated: true
ekos_estate_version: 5
doc_id: SRC-LOGIC
purpose: "Routines, views and triggers of the source and what they read and write."
owner: "Data Architect"
status: generated
version: 1.d5846b
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# public.get_customer_balance()

- defined in: `postgres://pagila/public/function/get_customer_balance(p_customer_id integer, p_effective_date timestamp with time zone)`
- language: plpgsql · fidelity: statements · statements recovered: 4 · unrecovered: 0
- arguments: `p_customer_id integer, p_effective_date timestamp with time zone`
- returns: `numeric`

**Reads:** [FILM](../../source/data-model/other/film.md), [INVENTORY](../../source/data-model/other/inventory.md), [PAYMENT](../../source/data-model/other/payment.md), [RENTAL](../../source/data-model/other/rental.md)

## Statements

| line | statement | condition | reads | writes |
|---|---|---|---|---|
| 16 | `sql` |  | film, inventory, rental |  |
| 23 | `sql` |  | film, inventory, rental |  |
| 31 | `sql` |  | payment |  |
| 36 | `return` |  |  |  |

