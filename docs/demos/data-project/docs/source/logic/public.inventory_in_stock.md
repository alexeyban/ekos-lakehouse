---
title: "public.inventory_in_stock()"
order: 5
ekos_generated: true
ekos_estate_version: 5
doc_id: SRC-LOGIC
purpose: "Routines, views and triggers of the source and what they read and write."
owner: "Data Architect"
status: generated
version: 2.edcb02
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# public.inventory_in_stock()

A plpgsql function of the source database: it reads 2 table(s) and writes none, returns `boolean`. Below: where it is defined, the tables it uses and its statements in order.

- defined in: `postgres://pagila/public/function/inventory_in_stock(p_inventory_id integer)`
- language: plpgsql · fidelity: statements · statements recovered: 7
- arguments: `p_inventory_id integer`
- returns: `boolean`

**Reads:** [INVENTORY](../../source/data-model/other/inventory.md), [RENTAL](../../source/data-model/other/rental.md)

## Called by

| kind | name |
|---|---|
| Procedure | `public.film_in_stock` |
| Procedure | `public.film_not_in_stock` |

## Statements

| line | statement | condition | reads |
|---|---|---|---|
| 12 | `sql` |  | rental |
| 16 | `if` | `v_rentals = 0` |  |
| 17 | · `return` |  |  |
| 20 | `sql` |  | inventory, rental |
| 25 | `if` | `v_out > 0` |  |
| 26 | · `return` |  |  |
| 28 | · `return` |  |  |

