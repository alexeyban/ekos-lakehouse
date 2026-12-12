---
title: "public.inventory_held_by_customer()"
order: 4
ekos_generated: true
ekos_estate_version: 5
doc_id: SRC-LOGIC
purpose: "Routines, views and triggers of the source and what they read and write."
owner: "Data Architect"
status: generated
version: 1.e3407d
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# public.inventory_held_by_customer()

- defined in: `postgres://pagila/public/function/inventory_held_by_customer(p_inventory_id integer)`
- language: plpgsql · fidelity: statements · statements recovered: 2 · unrecovered: 0
- arguments: `p_inventory_id integer`
- returns: `integer`

**Reads:** [RENTAL](../../source/data-model/other/rental.md)

## Statements

| line | statement | condition | reads | writes |
|---|---|---|---|---|
| 9 | `sql` |  | rental |  |
| 14 | `return` |  |  |  |

