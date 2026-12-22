# Devlog 80 — ekos-flow's graph from the repository at a commit, its diff, and the ledger cross-check (EKOS RFC 0312, P5.5)

**Date:** 2026-12-22
**Branch:** main

## Summary

ekos-flow now derives its graph from the pipeline repository, so nobody writes it. A new crate, `flow-graph`, reads the repository's files, or any git commit of them, into assets and edges. It covers sync, CDC services, bronze, silver, gold, DuckDB marts, dashboards, maintenance and health. It reads them with the readers the generators and the native runner already use. The dbt project reader moved out of `lake-run` into a light crate, `lake-project`, so the scheduler does not link DataFusion.

The repositories tried:

| Repositories | Result |
| --- | --- |
| 144 local pipeline repositories | 142 build a graph; the other 2 hold a real defect, which dbt would also refuse |
| iDempiere and Dolibarr | the graph agrees with the lineage EKOS compiled from the same files on every edge (861 and 447) |
| The Pentaho translation | the cross-check found two gaps in EKOS's dbt analyzer |

---

## P5.5 — graph builder, graph diff, ledger cross-check

### What was built

| Part | Does |
| --- | --- |
| `crates/lake-project` (moved from `lake-run`, history kept) | the dbt project reader. `Project::read_structure` reads a project on any profile, without its environment: an unset `env_var` is `<env:NAME>`, and run hooks and macro copies are skipped. `Project::read` is unchanged, and `lake-run::build` refuses a structure-only project |
| `crates/flow-graph` | `build(dir)`, `at_commit(repo, rev)` (`git archive`, the working tree untouched), `Graph::steps(schedule)` in dependency order with idempotency per RFC 0312 §4.2, `diff::diff`, `lineage::cross_check` |
| `ekos-flow graph [--at rev] [--steps pipeline\|maintenance] [--json]`, `ekos-flow graph diff <from> [<to>]` | the graph and what a commit changes |
| `lakehouse graph check [--json]` (lakehouse-ext, class read) | the graph against the latest compiled model's `DependsOn` edges between dbt nodes, each with the line the ledger read |
| `lake-project`: a snapshot file of comments alone | the translator's disabled snapshot (RFC 0204) is no snapshot. It used to stop the native runner; dbt reads nothing from it |

### The graph

- **Keys are Dagster's:**
  - `lakehouse/sync`, `bronze/<schema>__<table>` and `lakehouse/health`;
  - for a dbt node, its `meta.dagster.asset_key`, else its name;
  - `gold_duckdb/<model>`, `dashboard/<key>`, `maintain/<table>` and `cdc/<source>`.

  The P5.21 conformance comparison can therefore match the two orchestrators' assets by name.
- **Edges are finer than Dagster's:**
  - a DuckDB mart needs the two or three silver models it reads, where Dagster makes every mart wait for all of silver;
  - the marts still share one step (`gold_duckdb/publish`), because the marts file is published whole;
  - a dashboard needs the marts its charts name.
- **A dbt source that is not a table of the plan** becomes an `external` asset with a note: Pentaho's landed files (RFC 0279/0291), for example. Nothing runs it, and the models that read it run without it. Partitioned ETL packages (`orchestration/`, RFC 0285) are not in the graph, and a note says so.
- **Idempotency follows §4.2.** On the Trino profile an incremental load is not idempotent: iDempiere has 715 such steps of 1,704, and ekos-flow will not retry them after a loss. On the native profile it is idempotent.

### Results

| Check | Result |
| --- | --- |
| Corpus: every local repository with a `lakehouse.lock.json` (demo estates, the Phase 4 builds, the Pentaho and Talend translations) | **142 of 144** build a graph. The 2 that do not are the reduced Dolibarr build (`p421/doli-m`): its marts were copied from the full estate and call `source('silver_doli_dolibarr', …)`, while its prefix makes the source `silver_dlm_dolibarr`. dbt refuses it the same way |
| iDempiere (849 tables) | 2,553 assets, 4,261 edges; read from a git commit in **1.4 s**, and HEAD agrees with the working tree |
| Dolibarr, Trino and native profiles | 1,326 assets each, identical edges and idempotency on both; 883 pipeline steps, 440 maintenance steps |
| Cross-check, iDempiere | 861 model edges in the graph, 861 in the ledger, **861 agreed** |
| Cross-check, Dolibarr | **447 of 447 agreed** (440 silver → bronze, 7 mart → silver through the DuckDB project's sources) |
| Cross-check, the lakehouse-docs fixture | 11 agreed; 1 only in the graph: the snapshot `public__customer_history` → `public__customer` |
| Cross-check, the Pentaho → Iceberg demo | 343 agreed; **54 only in the graph**, every one through a snapshot; **102 unresolved**, every one an edge out of a model the translator disabled (`enabled=false`), checked against the files |
| Tests | `flow-graph`: the fixture's assets and edges; steps in dependency order run to the end through P5.4's scheduler; a commit read from a subdirectory of a git repository and diffed against a changed tree; an external source; the cross-check both ways |

### Decisions

- **One reader for the build and the graph.** RFC 0312 §3 asks that the graph and `ekos-lake build` not disagree on what a model reads. Moving the reader into `lake-project` keeps it one function without the engine. The structure mode relaxes only what cannot change an edge: the profile, the environment, run hooks and macro copies.
- **The cross-check reads the latest compile (`ckm/model.json`), not the ledger's history.** The ledger keeps a deleted model's objects and edges for ever; the compiled model is the repository as it is now.
- **The two disagreements are EKOS's to fix, not the graph's.** EKOS's dbt analyzer (RFC 0117) does not read snapshots, and it compiles disabled models with their edges. Both are recorded as open items in EKOS's TODO; nothing here works around them.

---

## Knowledge Captured

- `git archive <sha>:<path>`, run inside a subdirectory, archives only paths under that subdirectory, so `HEAD:pipeline` from within `pipeline/` is empty. Run it from `--show-toplevel`.
- The generated DuckDB gold project has `on-run-start: "{{ ekos_attach_silver() }}"`. A reader that renders every Jinja string in `dbt_project.yml` must leave hooks alone.
- Pentaho translations write `{{ config(enabled=false) }}` models and comment-only snapshot files. dbt reads neither, and a reader must not either.
- `lake-project`'s warning "there is no model `x`" for YAML describing a disabled model goes to standard output through tracing. Filter it when parsing a command's output.
- Compiling a pipeline repository into EKOS (no model calls) took 70 s for Dolibarr (commit 56 s) and 336 s for iDempiere.

---

## Files Changed

| File | Change summary |
| --- | --- |
| `crates/lake-project/*` | new crate: `project.rs`, `jinja.rs` moved from `lake-run`; `read_structure`; comment-only snapshot files |
| `crates/lake-run/*` | re-exports `lake-project`; `build` refuses a structure-only project |
| `crates/flow-graph/*` | new crate: graph, steps, diff, lineage cross-check; `tests/graph.rs` |
| `crates/ekos-flow/src/main.rs` | `graph`, `graph diff` |
| `crates/lakehouse-ext/src/graph_check.rs`, `lib.rs`, `Cargo.toml` | `lakehouse graph check` (class read) |
| `Cargo.toml` | two workspace members |
| `README.md` | Phase 5 row |
| `devlogs/devlog_80.md` | this file |
