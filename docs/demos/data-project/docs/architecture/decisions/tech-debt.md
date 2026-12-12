---
title: "Technical debt register"
order: 0
ekos_generated: true
doc_id: DEBT
purpose: "Broken references, dead code, cycles and quality metrics below their target."
owner: "Solution Architect"
status: generated
version: 2.70f7f9
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Technical debt register

## Data product

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

Quality metrics of the generated project below their target, and transformation specifications whose logic could only partly be described. Each is work owed, not a defect in the data.

_None in the collected evidence._

## Source application

Work the source application's code owes, from the RFC 0233 reference integrity check: references that resolve to nothing or to several objects, and dependency cycles.

Module cycles: **0**. Unused tables and views: **none**. Details: [Findings](../../source/findings/index.md).

| kind | reference | where | why |
|---|---|---|---|
| `UnresolvedReference` | `if` | postgres://pagila/public/function/get_customer_balance(p_customer_id integer, p_effective_date timestamp with time zone):1 | no compiled routine or built-in function has this name |
| `UnresolvedReference` | `group_concat` | postgres://pagila/public/view/film_list:1 | no compiled routine or built-in function has this name |
| `UnresolvedReference` | `group_concat` | postgres://pagila/public/view/nicer_but_slower_film_list:1 | no compiled routine or built-in function has this name |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="debt-plan" -->
<!-- Which debt is paid down when, and by whom. -->
<!-- /ekos:manual -->
<!-- ekos:manual id="source-debt-plan" -->
<!-- Which debt is paid down when, and by whom. -->
<!-- /ekos:manual -->
