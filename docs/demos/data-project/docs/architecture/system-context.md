---
title: "System context (C4 level 1)"
order: 26
ekos_generated: true
doc_id: SA-C4-1
purpose: "The data product, the people who use it and the systems around it."
owner: "Solution Architect"
status: generated
version: 2.ca4054
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# System context (C4 level 1)

C4 level 1: the data product, the people around it and the systems it talks to. People come from `[[owners]]`, consumers from `[[consumers]]` and the dashboards, other systems from `external-systems`.

```mermaid
C4Context
  title System context: Pagila rentals lakehouse (EKOS demo)
  System(dp, "Pagila rentals lakehouse (EKOS demo)", "bronze 16, silver 16, gold 2 tables")
  System_Ext(src, "PostgreSQL 18 (Pagila sample database)", "source")
  System_Ext(ekos, "EKOS", "plans and generates the pipeline, records every run")
  Rel(src, dp, "rows")
  Rel(ekos, dp, "generates and checks")
```

| Element | Name | Role |
|---|---|---|
| system | Pagila rentals lakehouse (EKOS demo) | this data product |
| external system | PostgreSQL 18 (Pagila sample database) | source |
| external system | EKOS | plans and generates the pipeline, records every run |
