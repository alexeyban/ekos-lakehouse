---
title: "ADR-004 — Orchestrator: Dagster (generated project)"
order: 34
ekos_generated: true
doc_id: ADR
purpose: "One record per decision - context, decision, alternatives, rationale, consequences, status."
owner: "Solution Architect"
status: generated
version: 2.932d52
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# ADR-004 — Orchestrator: Dagster (generated project)

This decision record says what was decided about the platform, why, and what follows from it.

- **Status:** Accepted
- **Kind:** platform

## Context

Asset model matches medallion layers. Settings in the plan: `bronze-schedule`: `0 * * * *`; `maintenance-schedule`: `0 3 * * *`.

## Decision

Dagster project generated outside the core.

## Consequences

Replaceable later (e.g. Airflow).

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="adr-004-alternatives" -->
<!-- The options considered and why they were not taken. -->
<!-- /ekos:manual -->
<!-- ekos:manual id="adr-004-rationale" -->
<!-- Why this option: the forces that decided it. -->
<!-- /ekos:manual -->
