---
title: "public.last_updated()"
order: 7
ekos_generated: true
ekos_estate_version: 5
doc_id: SRC-LOGIC
purpose: "Routines, views and triggers of the source and what they read and write."
owner: "Data Architect"
status: generated
version: 2.a2d0d4
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# public.last_updated()

A plpgsql function of the source database: it touches no table, returns `trigger`. Below: where it is defined, the tables it uses and its statements in order.

- defined in: `postgres://pagila/public/function/last_updated()`
- language: plpgsql · fidelity: statements · statements recovered: 2
- returns: `trigger`

## Called by

| kind | name |
|---|---|
| Trigger | `last_updated` |

## Statements

| line | statement | condition | reads | writes |
|---|---|---|---|---|
| 6 | `assign` |  |  |  |
| 7 | `return` |  |  |  |

