# Phase 8, stage A: findings of the first run (2026-12-25)

What three containers on one server showed about Ballista and Sail under the models EKOS Lakehouse generates.
The commands, versions and every numbered finding are in [README.md](README.md); this page is the summary and the
decision it supports.

**Read this first.** Everything ran on one host: 6 physical cores, 62 GiB, one disk. The "nodes" are containers.
Nothing here is a benchmark, and no time compares the engines. Stage A answers one question: is it worth going on
to real machines? Stages B and C (the Iceberg matrix, three machines, scale factor 100) are not done.

## The four checks

| Check of the plan | Done in stage A | Not done |
|---|---|---|
| 1. Bring-up on three nodes | Both engines up over the Phase 4 catalog and object store, versions pinned, manual steps listed | Real machines |
| 2. Generated models and V1–V3, unchanged | All 853 models of the iDempiere demo on both; V1–V3 and the planted change on Ballista built with the engine's functions | V1–V3 on Sail; the generated dbt tests; a load from the source |
| 3. Iceberg read and write | One table per engine: created, appended to, read back by iceberg-rust, pyiceberg and the other cluster; on Sail also delete, update, one added column | The matrix: partitions, merge, schema changes, delete files, two writers, a killed executor, Trino as reader |
| 4. TPC-H | 22 queries at scale factor 10 on both, answers compared | Scale factor 100, four configurations, three runs, memory during a query, the `native` and `trino` base lines |

## Results

### Ballista

| | Result |
|---|---|
| Bring-up | One Compose file, the upstream images. Scheduler and three executors registered in 0.5 s |
| Models on the upstream images (56.0.0) | 848 of 853 run as written, rows equal to the native build. 4 run after two functions are renamed. 1 fails: masking needs `hmac_sha256` |
| Models on Ballista 54.1.0 built with `lakehouse-engine`'s functions | 853 of 853 as written, rows equal |
| V1–V3 on that build | 853 of 853 equal; the planted change found on 468 of the 468 tables that have a row |
| Iceberg | No catalog in the executors. Reading: the client finds the snapshot's files, the executors read them. Writing: the cluster computes, the client writes the files and commits with `lakehouse-engine`'s own write. Both read back equal by iceberg-rust and by Sail |
| TPC-H, scale factor 10 | 22 of 22; 21 answers equal to Sail's |

### Sail

| | Result |
|---|---|
| Bring-up | No cluster mode outside Kubernetes: a local kind cluster of three nodes, an image built here, a deployment written here. 49 s to a server |
| Models (0.8.0) | 0 of 853 as written: a double-quoted name is text in Spark SQL. With names in backticks, 848 equal to the native build; the 4 gold models equal in value, one column's type differs; 1 fails on the masking functions |
| V1–V3 | Not run: there is no canonical form for Spark SQL (EKOS RFC 0155) |
| Iceberg | Reads and writes through the Phase 4 REST catalog: create, append, delete, update, add a column. iceberg-rust and pyiceberg read the result equal. It places a table at `<warehouse>/<table name>/`, and a dropped table's name cannot be used again |
| TPC-H, scale factor 10 | 22 of 22; 21 answers equal to Ballista's |

### What the two share

- Query 1 differs in the last digit of two decimal averages: Ballista cuts, Sail rounds.
- Neither needed a change to a TPC-H query text.
- Neither is a drop-in for `ekos-lake`: generated models rely on functions `lakehouse-engine` adds to DataFusion
  (`ekos_*`, `hmac_sha256`, `to_hex`, `to_utf8`), and five of the 853 models call them.

## What it means for the profile

1. **`distributed` on Ballista is a build of ours, not the upstream images.** The engine's functions have to be in
   the client, the scheduler and every executor. Ballista has the hooks for exactly that (a session builder for
   the scheduler, a function registry for the executor); the spike's three binaries are about 60 lines over
   Ballista's own entry points.
2. **The DataFusion version ties the two together.** `lakehouse-engine` is on DataFusion 54.2 and so the spike
   used Ballista 54.1.0. Ballista 56.0.0 needs the engine on DataFusion 56; from then on they move as one set,
   like the iceberg crates do today.
3. **Design 2 for writes is the one that exists.** A Ballista query is a stream of record batches, and
   `lakehouse-engine`'s write takes one. The commit path is Phase 4's, tested. Its limit: every written row passes
   through one process. Design 1 (executors write and commit) depends on `ballista-iceberg`, which is experimental,
   read-only and unpublished; it was not tried.
4. **Reading Iceberg without delete files needs nothing new;** with them it needs Iceberg in the executors. The
   native profile writes delete files (merge-on-read upserts), so this is the first gap to close in stage B.
5. **Sail as a `spark` profile would need a dialect of the generated SQL,** not a few function renames: quoting,
   timestamp types, the masking functions, and a canonical form for reconciliation. That is the emitter work of a
   new profile. As an engine for a client's own Spark jobs it showed more than expected: Iceberg writes worked
   against our catalog on the first try.

## Go or no-go, for going on to stages B and C

| Engine | Stage A says | Open before a final answer |
|---|---|---|
| Ballista, for `distributed` | **Go on.** The claim under test held: the generated models run unchanged and reconcile, once the engine's functions are in the cluster | Delete files; the write path under size; three machines; scale factor 100; the generated tests; what happens when an executor dies |
| Sail, for an optional `spark` | **Go on as a checked engine, not as a profile.** It runs, reads and writes our tables; it does not take the generated SQL | Whether a client's Spark SQL and PySpark jobs run on it (stage D's dialect work); table placement in the catalog; worker capacity per session |

This is the answer for one host and one estate. A no-go can still come from stage B or C.

## Raw data

The scripts are in this directory. The run outputs (per-model results and comparisons, the reconciliation lines,
the TPC-H answers) were written to a scratch directory and are not committed: they are reproduced by the commands
in the README from the demo repository and an Oracle testbed load.
