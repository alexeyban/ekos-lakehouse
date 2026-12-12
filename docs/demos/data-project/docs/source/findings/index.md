---
title: "Findings"
order: 7
ekos_generated: true
ekos_estate_version: 5
doc_id: SRC-FIND
purpose: "Conflicts between sources and integrity findings in the source code and schema."
owner: "Data Architect"
status: generated
version: 1.7c412b
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Findings

## Code ↔ database conflicts

Open conflicts about in-scope tables, by type:

_None._

_None._

## Invalid database objects

_None._

## Write behaviour classes

| updates | deletes | tables |
|---|---|---|
| `no_updated_column` | deleted_by_cascade | 1 |
| `no_updated_column` | never_deleted_in_code | 70 |

## Reference integrity

References resolved: **96.7%** (cross-system: 100.0%). Module cycles: 0. Unused tables and views: none. Checked at commit 2026-12-12 06:14 UTC.

| language | reachability |
|---|---|
| `python` | unsupported: no call graph is recovered, and neither `__main__` nor package entry points are read |
| `sql` | 0 of 0 routines reachable (—), 0 unreachable, 0 dynamic (—) |

Errors and warnings (3); coverage gaps and other notes are in `ekos check refs`:

| severity | kind | reference | where | why |
|---|---|---|---|---|
| error | `UnresolvedReference` | `if` | postgres://pagila/public/function/get_customer_balance(p_customer_id integer, p_effective_date timestamp with time zone):1 | no compiled routine or built-in function has this name |
| error | `UnresolvedReference` | `group_concat` | postgres://pagila/public/view/film_list:1 | no compiled routine or built-in function has this name |
| error | `UnresolvedReference` | `group_concat` | postgres://pagila/public/view/nicer_but_slower_film_list:1 | no compiled routine or built-in function has this name |
