---
title: "Data lifecycle"
order: 24
ekos_generated: true
doc_id: DA-LIFE
purpose: "Retention, history and deletion handling per layer."
owner: "Data Architect"
status: generated
version: 2.7dc066
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Data lifecycle

How long data stays in each layer, what history is kept and how deletions travel. Retention targets come from `[retention]` in `lakehouse-docs.toml`; Iceberg maintenance runs on `0 3 * * *`.

| Layer | History kept | Snapshots | Deletion |
|---|---|---|---|
| Bronze | full-load tables: the current copy only (older copies through snapshots); incremental tables: every loaded change row | Iceberg snapshots kept 7d (`expire_snapshots`), orphan files removed after 7d | tombstone rows where delete detection is on |
| Silver | the current row per key only | rebuilt by every dbt run; Iceberg snapshots as for bronze | deleted rows removed |
| Gold | as the mart definition aggregates it | rebuilt by every dbt run | follows silver |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="lifecycle-archive" -->
<!-- Archiving, legal holds and the deletion requests the product must honour. -->
<!-- /ekos:manual -->
