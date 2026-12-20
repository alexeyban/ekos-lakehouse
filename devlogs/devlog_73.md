# Devlog 73 — Packaging of the native profile: image, static programs, chart, installer; Azure and Google storage (EKOS RFC 0308, 0309, P4.20)

**Date:** 2026-12-20
**Branch:** main

## Summary

A native project can be installed with one command, run from one image, put on Kubernetes with a chart, or run with two static
files. `ekos-lake` knows `abfss://` and `gs://`.

| Check | Result |
|---|---|
| `lakehouse install --engine native` from nothing; a second project; `--uninstall --purge` | 1 min 45 s, 4 healthy; 2 healthy; nothing left |
| The chart on k3s: sandbox, generated project, job by Dagster's server, SQL over TLS, a new pod on the old volume | green; a wrong password and bronze are refused |
| Static programs in a bare Alpine: Pagila loaded and built | 16 of 16, 17 of 17, as fast as the ordinary build |
| `gs://` on an emulator: load, build, maintain, 2 marts | green |
| `abfss://` on a real account, made for the test and deleted: load, history, 2 marts, a delete, compaction, a planted orphan, a SAS token | 16 of 16 green, that orphan and no other |
| The stack at rest | 725 MiB, 516 of them Dagster |

## Decisions

- **One image for the three uses,** by its command. 1.16 GB: Dagster and dbt 541 MB, the two programs 314 MB.
- **Dagster's steps have a container of their own in the pod** (a code server), with the memory; its web page and its daemon have
  little. Only one pod: the ledger and the repository are on one volume.
- **Marts on Azure and Google read exported Parquet.** DuckDB's extensions for them would be one more sign-in to configure,
  and the tables that marts read are few.
- **The Azure offer:** there is none to update yet; it is RFC 0320's. What it needs from here is the image, the chart and
  `abfss://`.

## Knowledge Captured

- **musl's allocator makes a load with four readers three times as slow.** mimalloc, for that target only, gives it all back.
- Dagster's web server and daemon both make its SQLite database when there is none, at the same time, and break it
  (`alembic_version has more than one head`). It is made once before they start.
- A static program cannot `dlopen`, so no Oracle client.
- `COPY` keeps the file mode of the checkout: an entrypoint that is not executable there is not in the image either.
- `docker compose up` without names starts every service of every `-f` file: the native files are added only when they are meant.
- The installer used one Compose project name for every EKOS home on a machine; `EKOS_LH_COMPOSE_PROJECT` gives another.

## Open

- Azure by a managed or a workload identity, and the chart there.
- Nothing is published: no image on ghcr.io, no release with `ekos-lake` in it.
- arm64.
