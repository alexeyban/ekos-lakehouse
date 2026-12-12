---
title: "Operations"
order: 80
ekos_generated: true
doc_id: OPS-IDX
purpose: "How the pipeline is run, watched and recovered."
owner: "Platform Engineer"
status: generated
version: 1.7f0062
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Operations

| Page | Covers |
|---|---|
| [Pipeline catalog](../operations/pipeline-catalog.md) | every job: schedule, inputs, outputs, owner, recorded runs |
| [Error handling](../operations/error-handling.md) | dropped and masked records, behaviour on test failure |
| [Runbooks](../operations/runbooks/index.md) | one per pipeline: run time, retry, idempotency, recovery |
| [Monitoring](../operations/monitoring.md) | what is watched, thresholds, where alerts go |
| [Backup and recovery](../operations/backup-recovery.md) | Iceberg snapshots, time travel, restore commands |
| [CI/CD](../operations/ci-cd.md) | workflows and how a change reaches production |
| [SLAs and data contracts](../operations/sla.md) | freshness, availability, per-table contracts |
| [Schema changes](../operations/schema-changes.md) | open proposals and applied changes |
| [Change log](../operations/changelog.md) | every commit to the pipeline repository |
