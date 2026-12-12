---
title: "public.film_not_in_stock()"
order: 2
ekos_generated: true
ekos_estate_version: 5
doc_id: SRC-LOGIC
purpose: "Routines, views and triggers of the source and what they read and write."
owner: "Data Architect"
status: generated
version: 1.7d4057
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# public.film_not_in_stock()

- defined in: `postgres://pagila/public/function/film_not_in_stock(p_film_id integer, p_store_id integer, OUT p_film_count integer)`
- language: sql · fidelity: signature · statements recovered: 0 · unrecovered: 0
- arguments: `p_film_id integer, p_store_id integer, OUT p_film_count integer`
- returns: `SETOF integer`

**Reads:** [INVENTORY](../../source/data-model/other/inventory.md)

