# Devlog 61 — MySQL and MariaDB into bronze with ekos-cdc (EKOS RFC 0306)

**Date:** 2026-12-18
**Branch:** main

## Summary

`lakehouse plan` proposes `cdc` for MySQL-engine sources, `lakehouse cdc run` streams them through ekos-cdc's
new binlog connectors (MySQL, or MariaDB with `flavor = "mariadb"`), and `reconcile` waits for the binlog's
end. Sakila: 16 of 16 green on MySQL 8.4 (15 streamed, `address` batch for its geometry column) and on
MariaDB 11.4 (16 streamed).

## What changed

| File | Change |
|---|---|
| `crates/bronze/src/cdc.rs` | `CdcTarget.mariadb`; MySQL rendering (connector class per flavour, `mysql_server_id`, `database.include.list`, precise `bigint unsigned`); spatial and `vector` types not streamed |
| `crates/lakehouse-ext/src/settings.rs` | `mysql_cdc_target` from the `[[databases]]` entry; `[extensions.lakehouse.cdc] flavor` |
| `crates/lakehouse-ext/src/cdc.rs` | `binlog_position` (file sequence, position); MySQL source and stored positions; `column types of …` checks keep a table batch; wording |
| `docs/cdc.md`, `README.md` | MySQL and MariaDB |

## Knowledge captured

- **Reconcile's source session needs `REPLICATION CLIENT`** (MariaDB: `BINLOG MONITOR`) to read the binlog's end.
  It grants no write, so the read-only role keeps passing EKOS's write check.
- **InnoDB foreign-key cascades never reach the binlog.** Deleting a Sakila `rental` sets `payment.rental_id` to
  NULL inside the engine with no row event: no binlog reader sees it. The end-to-end workload deletes rows
  without cascading children; the docs say to keep such tables batch.
- **A stale release binary made bronze empty without an error**: the sink skips an event it cannot place
  (`source.schema` missing for MySQL before the fix), so the progress file counted events while bronze stayed
  empty. Rebuild the release binary after changing a crate it links.
- **MariaDB's Trino connector leaves geometry out** of `address`, so on MariaDB bronze has no column ekos-cdc
  would miss, and the table streams.
