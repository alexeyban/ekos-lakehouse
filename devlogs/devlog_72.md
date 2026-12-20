# Devlog 72 — Lakekeeper, RustFS, no service at all, and a catalog's move (EKOS RFC 0309, P4.16, P4.17)

**Date:** 2026-12-20
**Branch:** main

## Summary

`deploy/docker-compose.native.yml` is the native stack: RustFS, Lakekeeper and its database. The embedded catalog may be in
SQLite or PostgreSQL, over a directory or S3. `lakehouse catalog move` gives a project's tables to another catalog by name.

| Check | Result |
|---|---|
| Pagila, 33 tables, Polaris and SeaweedFS to Lakekeeper and RustFS, files too | 2 s; the same counts; loads, history, maintenance and marts go on |
| Back again with `--forget`; read by Trino | the same; both catalogs keep the files |
| Polaris to the embedded catalog over the same files, Polaris then stopped | green, marts too |
| A move without the files it needed | refused table by table, every table the old catalog's again |
| The old `lake.toml` after a move | refused by name, nothing written |
| A project in one directory with no service, by Dagster: bronze, silver, 2 marts, maintenance | green |
| iDempiere, 901 tables, on Lakekeeper and RustFS | 901 loaded and equal to the source, 901 models built |
| Its 1,802 tables to another catalog | 38 s |
| The stack after that run | Lakekeeper 45 MiB, its database 133 MiB, RustFS 180 MiB |

## Decisions

- **The marts ask no catalog.** `gold publish` has `ekos-lake` say where each silver table's metadata is, and writes a DuckDB
  file of views over those files; dbt-duckdb attaches it. So every catalog `ekos-lake` knows will do, and all marts of a run read
  silver at one moment. The Trino profile attaches Polaris as before.
- **A moved table names its owner, first in the old catalog, then in the new.** Between the two steps it belongs to nobody who
  could write it. When the second step fails, the first is taken back.
- **A name, not an address, tells catalogs apart:** one catalog has another address inside Docker.
- **Files keep their paths when they are copied,** because an Iceberg table's metadata holds them in full. So S3 goes to S3 with a
  bucket of the same name, and a directory goes nowhere.
- **Separate ports for the two stacks,** so that both are up while tables move.

## Knowledge Captured

- A catalog's drop may delete files: the name is taken out with `purgeRequested=false`, said outright. Polaris 1.8 and Lakekeeper
  0.15 both leave the files then.
- The name a move leaves in the old catalog leads to the table as it was. A way back must replace it, and only it: it has the
  same table uuid and names the other catalog as the owner.
- `marts edit` and the counts of a mart's steps still asked Trino in a native project; they read through `ekos-lake` now.
- `tokio_postgres` quotes the connection string in some errors, with the password: the parser's message is not passed on.

## Open

- Azure Blob and GCS: iceberg-rust's storage layer has both, behind features; for P4.20's Azure offer.
- Lakekeeper with sign-in, and credentials it vends, are not tried.
- PostgreSQL as the embedded catalog connects without TLS.
- `ekos-cdc` writes to a REST catalog only, and does not look at a table's owner.
