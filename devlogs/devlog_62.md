# Devlog 62 — Dolibarr: `lakehouse trace`, one mart per engine, one rule for floating-point totals (EKOS RFC 0325, 0326)

**Date:** 2026-12-18
**Branch:** main — `e62708c`, `ef0b52b`, `caf7234`, `e96756d`, `26cba18`, `743e580`, `7dc82bb`

## Summary

The Dolibarr reference estate (EKOS RFC 0325, MySQL 8.4 + PHP, 440 tables, CDC-fed bronze) found what a
DOUBLE-money ERP and a switched gold engine do to the lakehouse, and needed a way to show where one number comes
from. `lakehouse trace` (EKOS RFC 0326) follows a measure from the mart to silver, bronze, the source column, the
code that writes it and the migration DDL that changed it.

## What changed

| Commit | Change |
|---|---|
| `e62708c` | silver tests quote Trino's reserved words (`end`); no key test between columns of different landed types |
| `ef0b52b` | gold reconciliation tests: a sum within a relative 1e-9 (DOUBLE amounts add differently by order) |
| `caf7234`, `743e580`, `7dc82bb` | `lakehouse trace` (class read); EKOS pin `fccd6641` |
| `e96756d` | `marts merge` removes the mart's copy in the other gold engine's project |
| `26cba18` | `totals_equal`: one rule for marts and dashboards — integers exact, else relative 1e-9 |

## Knowledge Captured

- **Switching `[extensions.lakehouse.gold] engine` left the old engine's marts behind.** On Dolibarr the Trino
  copies of three DuckDB marts ran in every silver build, failed their exact DOUBLE tests and turned every
  dashboard reading those tables to *failing*. A mart lives in one engine's project; the merge now enforces it.
- **`dashboards publish` is Trino-gold only.** On DuckDB gold it compiles Trino SQL and reconciles chart totals in
  Trino, against whatever Iceberg gold tables exist (stale ones, here). Build DuckDB dashboards through Ask and
  `dashboards adopt/sync` until publish learns DuckDB.
- **The sandbox stack's Polaris is in-memory**: stopping the container orphans every table; the Dolibarr repository's
  `scripts/catalog-register.py` registers them again from their newest metadata files.
- **A writer statement built in several ways is one call site**: the PHP analyzer records each variant; the trace
  groups them by file, line and method.
