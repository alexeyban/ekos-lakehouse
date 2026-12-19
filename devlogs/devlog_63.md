# Devlog 63 — Spikes for a native engine: DataFusion and iceberg-rust against Trino (EKOS RFC 0308–0311)

**Date:** 2026-12-19
**Branch:** main

## Summary

`spikes/native-engine` answers P4.1–P4.3 of the Phase 4 plan on real iDempiere data. The full account is EKOS
devlog_416 and the spike's README. Nothing in the product changed, and the RFCs wait for acceptance.

## Knowledge Captured

- Every silver and gold model the generators write is `materialized='table'`. A native engine needs "replace the
  table in one commit" first; merge is for translated Pentaho / Talend models and declared history.
- Quoted upper-case names work on Trino only because it folds them. Any other engine needs lower-case names in the
  SQL (DuckDB's Iceberg reader too).
- Spark with Iceberg 1.10 cannot read some Trino-written tables with its default reader; see EKOS devlog_416.
- Trino reads a table name with `$` as a metadata table: use `iceberg_name`, never a folder's name.
