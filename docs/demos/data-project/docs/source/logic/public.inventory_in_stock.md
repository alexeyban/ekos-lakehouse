---
title: "public.inventory_in_stock()"
order: 5
ekos_generated: true
ekos_estate_version: 5
doc_id: SRC-LOGIC
purpose: "Routines, views and triggers of the source and what they read and write."
owner: "Data Architect"
status: generated
version: 1.f1b2f7
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# public.inventory_in_stock()

- defined in: `postgres://pagila/public/function/inventory_in_stock(p_inventory_id integer)`
- language: plpgsql · fidelity: statements · statements recovered: 7 · unrecovered: 0
- arguments: `p_inventory_id integer`
- returns: `boolean`

**Reads:** [INVENTORY](../../source/data-model/other/inventory.md), [RENTAL](../../source/data-model/other/rental.md)

## Called by

| kind | name |
|---|---|
| Procedure | `public.film_in_stock` |
| Procedure | `public.film_not_in_stock` |

## Statements

| line | statement | condition | reads | writes |
|---|---|---|---|---|
| 12 | `sql` |  | rental |  |
| 16 | `if` | `v_rentals = 0` |  |  |
| 17 | · `return` |  |  |  |
| 20 | `sql` |  | inventory, rental |  |
| 25 | `if` | `v_out > 0` |  |  |
| 26 | · `return` |  |  |  |
| 28 | · `return` |  |  |  |

