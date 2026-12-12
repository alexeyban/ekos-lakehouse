---
title: "Backup and recovery"
order: 84
ekos_generated: true
doc_id: OPS-BR
purpose: "The recovery mechanisms that exist and the commands that restore."
owner: "Platform Engineer"
status: generated
version: 2.131f34
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Backup and recovery

Every bronze, silver and gold table is an Iceberg table: each load or build is a snapshot, and earlier snapshots stay readable until the maintenance job expires them (after 7d). That is the recovery mechanism the pipeline has; a copy elsewhere is not part of it. Each bronze run report records the snapshot it wrote.

## Restore

```sql
-- The snapshots of a table
SELECT snapshot_id, committed_at, operation FROM iceberg.<schema>."<table>$snapshots" ORDER BY committed_at;
-- Read a table as it was
SELECT * FROM iceberg.<schema>.<table> FOR VERSION AS OF <snapshot_id>;
SELECT * FROM iceberg.<schema>.<table> FOR TIMESTAMP AS OF TIMESTAMP '2026-01-31 00:00:00 UTC';
-- Put a table back to a snapshot
ALTER TABLE iceberg.<schema>.<table> EXECUTE rollback_to_snapshot(<snapshot_id>);
```

Bronze can also be rebuilt from the source: `ekos-lakehouse lakehouse reload --table <schema.table>` reloads it in full on the next run, and silver and gold are rebuilt from bronze by `dbt build`. The pipeline code is in Git.

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="backup-dr" -->
<!-- Recovery time and point objectives, backups of the object storage and catalog database, the DR scenarios and their tests. -->
<!-- /ekos:manual -->
