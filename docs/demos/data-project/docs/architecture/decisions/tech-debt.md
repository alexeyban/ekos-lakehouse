---
title: "Technical debt register"
order: 0
ekos_generated: true
doc_id: DEBT
purpose: "Broken references, dead code, cycles and quality metrics below their target."
owner: "Solution Architect"
status: generated
version: 1.9dd453
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Technical debt register

## Data product

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

Quality metrics of the generated project below their target, and transformation specifications whose logic could only partly be described. Each is work owed, not a defect in the data.

_None in the collected evidence._

### Plan

<!-- ekos:manual id="debt-plan" -->
_Which debt is paid down when, and by whom._
<!-- /ekos:manual -->

## Source application

Work the source application's code owes, from the RFC 0233 reference integrity check: references that resolve to nothing or to several objects, and dependency cycles.

Module cycles: **0**. Unused tables and views: **none**. Details: [Findings](../../source/findings/index.md).

| kind | reference | where | why |
|---|---|---|---|
| `UnresolvedReference` | `if` | postgres://pagila/public/function/get_customer_balance(p_customer_id integer, p_effective_date timestamp with time zone):1 | no compiled routine or built-in function has this name |
| `UnresolvedReference` | `group_concat` | postgres://pagila/public/view/film_list:1 | no compiled routine or built-in function has this name |
| `UnresolvedReference` | `group_concat` | postgres://pagila/public/view/nicer_but_slower_film_list:1 | no compiled routine or built-in function has this name |

### Plan

<!-- ekos:manual id="source-debt-plan" -->
_Which debt is paid down when, and by whom._
<!-- /ekos:manual -->
