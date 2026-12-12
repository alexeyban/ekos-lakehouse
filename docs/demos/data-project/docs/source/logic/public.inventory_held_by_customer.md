---
title: "public.inventory_held_by_customer()"
order: 4
ekos_generated: true
ekos_estate_version: 5
doc_id: SRC-LOGIC
purpose: "Routines, views and triggers of the source and what they read and write."
owner: "Data Architect"
status: generated
version: 2.acd1ac
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# public.inventory_held_by_customer()

A plpgsql function of the source database: it reads 1 table(s) and writes none, returns `integer`. Below: where it is defined, the tables it uses and its statements in order.

- defined in: `postgres://pagila/public/function/inventory_held_by_customer(p_inventory_id integer)`
- language: plpgsql · fidelity: statements · statements recovered: 2
- arguments: `p_inventory_id integer`
- returns: `integer`

**Reads:** [RENTAL](../../source/data-model/other/rental.md)

## Statements

| line | statement | condition | reads | writes |
|---|---|---|---|---|
| 9 | `sql` |  | rental |  |
| 14 | `return` |  |  |  |

