# Devlog 67 — Deletes and reconciliation on the native engine; Pagila without Trino (EKOS RFC 0308 P4.8)

**Date:** 2026-12-19
**Branch:** main

## Summary

`lakehouse deletes` and `lakehouse reconcile` read bronze with the engine the project uses
(`[extensions.lakehouse.native] enabled = true`). The control plane still decides: the bucketed key diff, the
mass-delete guard, the facts. `ekos-lake tombstone` only writes. Pagila on PostgreSQL 18 went through the whole cycle
with Trino used for nothing but making the plan.

| Pagila, 16 tables | Result |
|---|---|
| Reconciled with the source through `ekos-lake`, V1–V3, control fired | 16 of 16 |
| Equal to Trino's bronze, every column, lists and a pgvector column included | 15 of 16; `film` differs by the versions the Trino test itself wrote |
| One row deleted / 59 of 1,059 / 38 of 1,021 | marked / stopped by the guard / marked; green after each |

The generated files and queries of the Trino profile are byte-identical (`engine_identity`).

## Decisions

- **The reader says its dialect.** Reconciliation and the key diff had Trino written in on bronze's side.
- **Key-set tables get the guard.** The Trino profile runs `deletes.sql` for them, which nothing guards. On the native
  engine they take the bucketed diff on every run.
- **Keys go over standard input**, as canonical text: never an argument, a log line or a fact. An error counts them.
- **All or none.** A key that is not in bronze's current state fails the whole set: the diff is out of date.

## Knowledge Captured

- **A second database found three faults the first could not.** PostgreSQL's and SQL Server's readers call the sink from
  a runtime of their own, where tokio's blocking send panics; pgvector arrives as text; an Iceberg `uuid` is sixteen
  bytes to DataFusion. The conformance kit had passed with a *text* for its uuid case: a literal must have the type the
  column has.
- Inside one task, a future polled by another executor never gets a new tokio budget and can spin for ever:
  `tokio::task::unconstrained`.

## Open

- `generate`, Dagster and the installer do not know the native engine yet (P4.18, P4.19). Not tried: SQL Server, MySQL and
  MariaDB plans, and a purge table.
