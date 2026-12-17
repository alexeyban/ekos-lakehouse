# Devlog 60 — PostgreSQL into bronze with ekos-cdc (EKOS RFC 0307)

**Date:** 2026-12-17
**Branch:** main

## Summary

`lakehouse plan` proposes `cdc` for a PostgreSQL source, `lakehouse cdc run` streams it through ekos-cdc's new
PostgreSQL connector, and `reconcile` waits for the source's current WAL position. On Pagila (PostgreSQL 18.6) 14
tables streamed and 2 stayed batch; 16 of 16 reconciled green with the control after inserts, updates and hard
deletes.

## What changed

| File | Change |
|---|---|
| `crates/bronze/src/cdc.rs` | `CdcTarget` for `postgres` (`database.dbname`, `pgoutput`, `<source>_ekos_cdc` slot and publication, `filtered`); pgvector types not streamed |
| `crates/lakehouse-ext/src/settings.rs` | `postgres_cdc_target` from `source` / `source-database` |
| `crates/lakehouse-ext/src/cdc.rs` | `pg_current_wal_lsn()` as the source position; `ekos_confirmed` as the stored one; `Preflight::table_limits` (per-table `generated columns of …` checks keep a table batch); optional checks are not failures; the PostgreSQL DBA header |
| `docs/cdc.md`, `README.md` | PostgreSQL |

## Knowledge captured

- **PostgreSQL 18 generated columns are virtual by default** (`attgenerated = 'v'`): computed on read, never in
  the WAL, so no CDC tool carries them. Pagila's `film.length_hours` is one. A batch load sees it because its
  SELECT computes it.
- **A walsender sends keepalives only when its receiver has been quiet** for half of `wal_sender_timeout`; a
  client reporting status every 10 s never gets one unless it asks (`reply` = 1). Without them a quiet slot's
  confirmed position never reaches `pg_current_wal_lsn()` and `reconcile` times out.
- **A preflight check on a slot in use must not block**: the plan is re-made while the connector streams.
