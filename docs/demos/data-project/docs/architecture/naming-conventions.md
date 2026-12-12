---
title: "Naming conventions"
order: 25
ekos_generated: true
doc_id: REF-NAMING
purpose: "The conventions the generators apply and the objects that break them."
owner: "Data Architect"
status: generated
version: 1.631668
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Naming conventions

The conventions the generators apply, then every object that breaks one.

| Object | Convention | Applied by |
|---|---|---|
| Bronze namespace | `bronze_<source schema>` | namespace-prefix in the plan |
| Bronze table | the source table's name | bronze loader |
| Bronze row metadata | `_ekos_loaded_at`, `_ekos_run_id`, `_ekos_source_lsn`, `_ekos_op` | bronze loader |
| Silver model | `<source schema>__<table>` | silver generator |
| Gold model | `gold__<mart>` | gold generator |
| Snapshot | `<silver model>_history` | silver generator |
| Column | lower-case snake case, the source's name | generators |

## Objects that break a convention

None.
