---
title: "public.film_not_in_stock()"
order: 2
ekos_generated: true
ekos_estate_version: 5
doc_id: SRC-LOGIC
purpose: "Routines, views and triggers of the source and what they read and write."
owner: "Data Architect"
status: generated
version: 2.7d627c
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# public.film_not_in_stock()

A sql function of the source database: it reads 1 table(s) and writes none, returns `SETOF integer`. Below: where it is defined, the tables it uses and its statements in order.

- defined in: `postgres://pagila/public/function/film_not_in_stock(p_film_id integer, p_store_id integer, OUT p_film_count integer)`
- language: sql · fidelity: signature · statements recovered: 0
- arguments: `p_film_id integer, p_store_id integer, OUT p_film_count integer`
- returns: `SETOF integer`

**Reads:** [INVENTORY](../../source/data-model/other/inventory.md)

