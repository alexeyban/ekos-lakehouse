---
title: "Schema changes"
order: 83
ekos_generated: true
doc_id: OPS-CHG
purpose: "Source schema changes detected at run time and the pipeline's change log."
owner: "Data Engineer"
status: generated
version: 1.79ac1a
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Schema changes

Source changes are classified each run. Safe classes are committed; breaking classes become proposals with their impact (the silver columns and tests they reach).

## Waiting for a merge

_None._

## Applied changes (git history)

_None._

## Policy

| Change in source | Default action |
|---|---|
| New table | auto: bronze + silver generated |
| New nullable column | auto: Iceberg ADD COLUMN |
| Safe widening (int → bigint, …) | auto: type promotion |
| New NOT NULL column / default | proposal: backfill decision |
| Column rename | proposal: rename, never drop + add |
| Column or table drop | proposal with impact |
| Narrowing / incompatible type | proposal; table paused |
| Key change | proposal; silver dedup paused |
| Watermark trigger changed | proposal |

Overrides live in `[extensions.lakehouse.policy]`.
