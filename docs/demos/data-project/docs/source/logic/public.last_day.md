---
title: "public.last_day()"
order: 6
ekos_generated: true
ekos_estate_version: 5
doc_id: SRC-LOGIC
purpose: "Routines, views and triggers of the source and what they read and write."
owner: "Data Architect"
status: generated
version: 2.883f92
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# public.last_day()

A sql function of the source database: it touches no table, returns `date`. Below: where it is defined, the tables it uses and its statements in order.

- defined in: `postgres://pagila/public/function/last_day(timestamp with time zone)`
- language: sql · fidelity: signature · statements recovered: 0
- arguments: `timestamp with time zone`
- returns: `date`

## Called by

| kind | name |
|---|---|
| Procedure | `public.rewards_report` |

