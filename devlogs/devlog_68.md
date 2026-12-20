# Devlog 68 — The SQL endpoint, and two ways rows were lost (EKOS RFC 0311 P4.14)

**Date:** 2026-12-20
**Branch:** main

## Summary

`ekos-lake serve`: bronze, silver and gold, read-only, over the PostgreSQL wire protocol, with sign-in, roles by schema,
TLS and limits. A real Superset 4.1.1 browsed it over TLS and drew every time grain; SQLAlchemy 1.4 and 2, the JDBC driver
and `psql` work. Comparing its answers with PostgreSQL's found two faults under **every** query of the native engine.

| | Result |
|---|---|
| Questions asked of PostgreSQL 18 and of the endpoint over Pagila | 160: 127 equal, 8 equal to the digits shown, 8 errors on both, 6 differ for a known reason, 11 refused here |
| Catalog queries of DBeaver, Metabase, Grafana, pgAdmin, psql, pgcli | 19/19, 10/10, 2/2, 2/2, 18/18, 10/12 |
| Planted defects caught | 14 of 14 |

## Two ways rows were lost, in the engine

- **iceberg-datafusion 0.11** takes a cast off a column before it gives a condition to the scan, and one half of an `AND`
  out of a `NOT`. `CAST(amount AS INTEGER) = 3` scanned for `amount = 3`. The scan now gets only columns compared with
  literals (`session.rs::read_rightly`).
- **DataFusion 54.2** does the same in its optimizer: the cast moves to the literal, and `3.40` is not `3.00`. A cast that
  loses something is now a function the optimizer leaves alone (`casts.rs`).

The equivalence runs did not see them: the dialect writes `ekos_*` functions, not casts. Nothing written so far is affected.

## Decisions

- **`pgwire`, not `datafusion-postgres`'s server.** That one serves in the clear when its certificate cannot be read,
  shares one session among clients, limits only a query's planning, and turns a subquery on the outer row into NULL. Its
  catalog tables and rewrites are used for questions about the catalog alone.
- **Two checks, neither relying on the other:** the statement's text and its plan. The catalog is a third.
- **Queries have their own threads.** A join on a condition computes without a pause: on the connections' threads it
  stopped every client and the clock that should have stopped it.
- **A known emptiness instead of emulation.** A catalog question that cannot be planned and depends on `pg_constraint`,
  `pg_index` and the like has no rows here, and is answered so.

## Knowledge Captured

- Aborting a tokio task stops it at its next wait. DataFusion's nested loop join went on for minutes on twelve cores;
  a check inside its condition ends it at once, and `CooperativeExec` around a join does for the rest.
- A cancel comes on a new connection, which does not know the protocol's version: the same key is bytes there and a number
  at the sign-in. `pgwire` compares them as different.
- `datafusion-pg-catalog` reports `timestamptz` as `text`; Superset then offers no time column.
- A mutation run that is killed leaves its mutation behind. Compare the source with a copy afterwards: here it had left
  the TLS rule switched off.

## Open

- Client certificates; a limit on all roles together; DBeaver itself (its queries and driver were tried, not the program);
  many clients at once; Flight SQL (P4.15). The three faults above are worth reporting upstream.
