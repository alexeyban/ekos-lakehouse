---
title: "Components (C4 level 3)"
order: 28
ekos_generated: true
doc_id: SA-C4-3
purpose: "The components of the platform and the application code, and their responsibilities."
owner: "Solution Architect"
status: generated
version: 1.3eaf3a
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Components (C4 level 3)

C4 level 3: what the pipeline repository is made of and the ekos-lakehouse commands that write, run and check it. When the documentation also covers the source application's code, its own decomposition is under *Architecture › application*.

```mermaid
C4Component
  title Components: the pipeline repository and the commands that act on it
  Container_Boundary(repo, "Pipeline repository") {
    Component(bronze, "Bronze SQL", "Trino SQL", "create · load · watermark · maintenance per table (16 tables)")
    Component(silver, "Silver models", "dbt", "16 models with their tests")
    Component(gold, "Gold marts", "dbt", "2 marts from written definitions")
    Component(dag, "Orchestration", "Dagster", "assets · jobs and schedules (dagster/definitions.py)")
    Component(marts, "Mart definitions", "Markdown", "2 written descriptions (marts/)")
    Component(props, "Change proposals", "Markdown + git branches", "breaking source changes waiting for approval (proposals/)")
  }
  Container_Boundary(lh, "ekos-lakehouse (EKOS extension)") {
    Component(plan, "lakehouse plan / generate", "Rust", "reads the source catalog · decides each table's load mode · writes the bronze SQL ")
    Component(sync, "lakehouse sync", "Rust", "compares the live catalog with the plan; commits safe changes · proposes breaking")
    Component(recon, "lakehouse reconcile", "Rust", "compares source and bronze (counts · bucket and row hashes) with a planted contro")
    Component(report, "lakehouse run-report / status", "Rust", "records every run as a fact; computes health per table and layer")
    Component(check, "lakehouse check", "Rust", "lineage · test and documentation coverage · drift · lint")
    Component(martc, "lakehouse marts", "Rust", "drafts gold SQL from a description under an anti-invention check")
  }
  Rel(plan, bronze, "writes")
  Rel(plan, silver, "writes")
  Rel(sync, props, "opens")
  Rel(martc, gold, "drafts")
  Rel(martc, marts, "reads")
  Rel(dag, bronze, "runs")
  Rel(dag, silver, "builds")
  Rel(dag, gold, "builds")
  Rel(dag, report, "reports runs")
  Rel(check, silver, "measures")
```

| Component | Technology | Holds / does |
|---|---|---|
| Bronze SQL | Trino SQL | create, load, watermark, maintenance per table (16 tables) |
| Silver models | dbt | 16 models with their tests |
| Gold marts | dbt | 2 marts from written definitions |
| Orchestration | Dagster | assets, jobs and schedules (`dagster/definitions.py`) |
| Mart definitions | Markdown | 2 written descriptions (`marts/`) |
| Change proposals | Markdown + git branches | breaking source changes waiting for approval (`proposals/`) |
| `lakehouse plan / generate` | Rust | reads the source catalog, decides each table's load mode, writes the bronze SQL and dbt project |
| `lakehouse sync` | Rust | compares the live catalog with the plan; commits safe changes, proposes breaking ones |
| `lakehouse reconcile` | Rust | compares source and bronze (counts, bucket and row hashes) with a planted control |
| `lakehouse run-report / status` | Rust | records every run as a fact; computes health per table and layer |
| `lakehouse check` | Rust | lineage, test and documentation coverage, drift, lint |
| `lakehouse marts` | Rust | drafts gold SQL from a description under an anti-invention check |
