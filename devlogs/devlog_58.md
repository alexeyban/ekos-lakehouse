# Devlog 58 — SQL Server as a source engine (EKOS RFC 0322)

**Date:** 2026-12-17
**Branch:** main → main (EKOS 69a62b1f)

## Summary

SQL Server is the third built-in source engine, beside PostgreSQL and Oracle: planned, loaded in batch
through Trino's `sqlserver` connector or streamed by ekos-cdc's SQL Server connector, and reconciled at
V1–V3 in EKOS's new SQL Server canonical form. On AdventureWorks2022 `lakehouse plan` proposes `cdc` for
64 of 68 tables and `lakehouse reconcile` finds all 68 green with the control fired.

## What was built

| Piece | Where |
|---|---|
| `SourceEngine::SQLSERVER`, `SqlServerSpec`, type map, kit samples | `bronze/src/{engine,typemap_sqlserver,typemap_kit}.rs` |
| SQL Server `CdcTarget` (connector class, `database.names`, trust flag); not-streamed types | `bronze/src/cdc.rs` |
| Provider and `Source` (catalog from `sys.*`, seventh-digit measurement, rights-based write check) | `lakehouse-ext/src/{engines,source_sqlserver}.rs` |
| `[[databases]]` resolution by kind; SQL Server cdc target | `lakehouse-ext/src/settings.rs` |
| Positions: Oracle SCN or SQL Server commit LSN; the wait reads the streamed tables' change tables | `lakehouse-ext/src/cdc.rs` |
| Composite keys joined by the dialect (`CanonDialect::join_text`); control counts rows | `lakehouse-ext/src/reconcile.rs` |
| Trino catalog `adventureworks` | `deploy/trino/catalog/` |

## Knowledge Captured

- `sys.fn_cdc_get_max_lsn()` advances on idle marks (`tran_id = 0x00`); waiting for it never ends.
- ekos-cdc's SQL Server offset nests one position per database under `offset`.
- A `datetime2(7)` lands only when measured not to use the 100 ns digit (Iceberg keeps microseconds);
  an unmeasured or using one is refused with the reason.
- A `hierarchyid` root's canonical text is empty: an empty minimum key is not an empty table.
