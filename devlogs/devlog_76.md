# Devlog 76 — The migration guide and the Dolibarr demo on the native engine (EKOS RFC 0308, P4.24)

**Date:** 2026-12-21
**Branch:** main

## Summary

The last task of Phase 4. `docs/migrating-to-native.md` takes a project from the Trino profile to the native one, and
the people who query it with it. The Dolibarr estate of the Phase 3 demo was recorded again: built on the Trino profile,
switched, moved to Lakekeeper and RustFS, Trino stopped, then streamed, reconciled, built and queried. The video kit is in
`~/PycharmProjects/ekos-native-demo/video` (12:49, MP4, SRT, thumbnail, descriptions); nothing is published.

| In the recording (one run) | |
|---|---|
| `lakehouse switch native`, a dry run | 880 tables read by ekos-lake, the source read without Trino, nothing changed |
| `--apply` | one commit; no table loaded again; no mart proposal, the marts being DuckDB's already |
| `catalog move --copy-files --apply` | 880 tables, 7.49 MB copied, 22 s |
| At rest | Trino profile 4.3 GiB, two JVMs; native profile 0.95 GiB, none |
| An invoice through ekos-cdc | five versions in bronze within 0.25 s, the last equal to MySQL's row |
| Reconcile | 440 of 440 green, the planted change found in 249, 78 s |
| The Dagster job | 100 s, against 1,141 s on the Trino profile for the same project; the same orphan test fails on both |
| Marts | 6 of 6 measures equal to silver; the new invoice in them |
| `ekos-lake serve` | a role reading silver; bronze not found for it |

## The demo, extended

At the owner's request, five steps were added, captured after the first recording from the same project with its tables
unchanged: the stack piece by piece (Lakekeeper's console: the invoice table, its snapshots, the properties `ekos-cdc.progress`
and `ekos.catalog`; the files in RustFS), Dagster (both runs, 18:51 against 1:32; the job graph; lineage from bronze to the
marts; one asset's history across both engines; one Trino step's log, 5.4 s to start a process and 3.3 s of work, against
one native step for all 440 tables), Superset through `ekos-lake serve` (a chart on silver, 12 rows in 0.10 s), a detailed
comparison, and EKOS's part: the project's code compiled into its ledger (71,399 objects), the plan's evidence, and a mart
number traced back to the PHP line that writes it, through the native run's reconciliation. The video is 18:45.

## Decisions

- **The demo's source is a copy**: the Dolibarr database in its own MySQL with its own Dolibarr, so that the Phase 3
  estate, whose sign-off waits for its owner, stays as it was.
- **The recording shows the switch of a running project**, not a project made native from the start: the Trino build
  came first, off camera, and its numbers are on screen.

## Knowledge Captured

- **`catalog move --copy-files` keeps the files' paths**, and Lakekeeper accepts a table only under its warehouse's own
  prefix: another warehouse cannot take them. Moving into a warehouse that already holds those names is refused, as it
  should be.
- `run.sh` runs what it is given: a caption written as a command started a second endpoint.
- `pgrep -f trino-server` counts the shell that asks; `pgrep -x` by the process name does not.
- The endpoint started in 2 s with 9,776 tables in the catalog: every test estate of the machine.
- Dagster keeps the run history in `DAGSTER_HOME`, the project's: after the switch the native Dagster shows the Trino-era
  runs too, and an asset's history goes on across the engines, because the asset keys are the same.
- Lakekeeper's image serves a console at `/ui`; it warns that sign-in is off, which is true of the sandbox.
- Dagster keeps a schedule's state in `DAGSTER_HOME`: stopped once, it stayed stopped for the other profile's Dagster
  on the same project.

## Files Changed

| File | Change |
|---|---|
| `docs/migrating-to-native.md` | new: the checklist, the people who query, back again |
| `docs/native-engine.md`, `README.md` | links to it, the measured line |
| `tools/equivalence/stack/catalog/ndemo.properties` | the demo's copy of Dolibarr as a Trino catalog |
