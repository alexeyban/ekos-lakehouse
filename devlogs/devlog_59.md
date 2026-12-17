# Devlog 59 — MySQL and MariaDB as a source engine (EKOS RFC 0323)

**Date:** 2026-12-17
**PRs:** direct to main
**Branch:** main → main

---

## Summary

MySQL and MariaDB are the fourth built-in source engine: `SourceEngine::MYSQL` (alias `mariadb`), a type map from
MySQL's own `COLUMN_TYPE`, a source read through `ekos-plugin-mysql`'s read-only session, and reconciliation in
EKOS's new MySQL canonical form. Sakila plans 16 of 16 tables (15 incremental), loads into bronze and reconciles 16
of 16 green with the control on MySQL 8.4 and on MariaDB 11.4.

---

## EKOS RFC 0323 — the lakehouse source

### What was built
| Piece | Where |
|---|---|
| `SourceEngine::MYSQL`, `MySqlSpec` (capabilities: triggers/events need privileges, no usage statistics) | `crates/bronze/src/engine.rs` |
| Type map | `crates/bronze/src/typemap_mysql.rs` |
| `ON UPDATE CURRENT_TIMESTAMP` as the update proof of a watermark | `crates/lakehouse-ext/src/source_mysql.rs`, `crates/bronze/src/mode.rs` |
| Source, provider, settings | `crates/lakehouse-ext/src/{source_mysql,engines,settings}.rs` |
| Reconciliation quotes the source table in the source's dialect | `crates/lakehouse-ext/src/reconcile.rs` |
| Trino catalogs `sakila` (MySQL connector) and `sakilamaria` (MariaDB connector) | `deploy/trino/catalog/`, `deploy/docker-compose.lakehouse.yml` |

### Decisions
- **The server's `ON UPDATE` is the proof.** On PostgreSQL and Oracle a declared watermark is proved by a trigger that
  assigns it; a MySQL column the server maintains needs no trigger. It is recorded as an `UpdateTrigger` with no
  function, and the plan says "the server sets … on every update".
- **The source table is quoted by the source's dialect.** The reconcile unit used `"schema"."table"`, which SQL
  Server accepts; MySQL reads it as strings.

---

## Knowledge Captured

- Trino 483's MySQL connector reads `YEAR` as `date` and `SET` as a padded `char(n)`; the cast to `varchar` drops
  the padding, as MySQL does when it reads a `CHAR`.
- Trino's MariaDB connector reads `TIMESTAMP` as a zoneless `timestamp(n)` holding the server's wall-clock time;
  `CAST(… AS timestamp with time zone)` then applies Trino's zone. It is landed as
  `with_timezone(CAST(c AS timestamp(6)), 'UTC')`.
- A second incremental load writes every row tied with the stored watermark (`>=`): 999 unchanged films came back
  with the one changed. `current.sql` keeps the newest version, so reconciliation stays green.

---

## Files Changed
| File | Change summary |
|---|---|
| `crates/bronze/src/{engine,lib,mode,typemap_mysql}.rs` | MySQL engine, type map, server-maintained watermark wording |
| `crates/lakehouse-ext/src/{source_mysql,engines,settings,reconcile,lib}.rs` | Source, provider, settings, source-dialect quoting |
| `crates/lakehouse-ext/tests/engine_seam.rs`, `Cargo.toml`s | The fourth engine; `ekos-plugin-mysql` |
| `deploy/trino/catalog/sakila*.properties`, `deploy/docker-compose.lakehouse.yml` | Test-bed catalogs |
| `README.md` | A MySQL or MariaDB source |
