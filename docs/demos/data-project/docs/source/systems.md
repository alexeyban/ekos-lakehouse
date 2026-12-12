---
title: "Source systems"
order: 9
ekos_generated: true
doc_id: DA-SRC
purpose: "Every source system with its technology, data, connection, refresh, volume and limitations."
owner: "Data Architect"
status: generated
version: 2.5777fb
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Source systems

Every system data comes from. Volume is counted from the recorded runs (rows only); the class is the highest class of the system's columns (data classification). Engine limits of the source are on the source pages.

| System | Technology | Type | Data | Connection | Refresh | Volume | Format | Class | Known limitations |
|---|---|---|---|---|---|---|---|---|---|
| PostgreSQL 18 (Pagila sample database) | PostgreSQL 18 (Pagila sample database) | database | `public` (16 tables) | JDBC through the Trino catalog `pagila` | `0 * * * *` (14 full, 2 incremental) | 69,405 rows in 14 full-load tables (last run) | relational tables | Confidential | 3 column(s) land with a lossy type |

The rental OLTP database of the store front-ends. Public sample data (PostgreSQL License).

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="source-systems-owner" -->
<!-- Per system: owner, contact, availability window, maintenance windows. -->
<!-- /ekos:manual -->
