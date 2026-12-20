# Devlog 71 — One setting for the engine, and a switch with a dry run (EKOS RFC 0308, P4.19)

**Date:** 2026-12-20
**Branch:** main

## Summary

`engine = "native"` in `[extensions.lakehouse]` is the whole native profile. `lakehouse switch native|trino` takes a project
that is built already to the other engine, with its plan and its tables; without `--apply` it makes the change on a clone
of the pipeline repository, checks it there and says what it found.

| Check | Result |
|---|---|
| Two Pagila projects on one source, one switched to native and back, the other always on Trino; updates, deletes, a new column and a new table on the way; every table compared in Trino after each step | 34, 34, 34, 36, 36: all equal, history included |
| Two files that people wrote | translated, and byte for byte as before on the way back |
| The dry run on iDempiere's repository: 849 tables, 4 marts | nothing in the way, 27 s |
| A dry run or a refused switch | `ekos.toml` and the repository untouched |

## Decisions

- **The dry run is the change, made elsewhere.** A clone, the same code, then `ekos-lake` reads the project and a row of
  every table, and the source is planned without Trino. A list of what would be done could be wrong about it.
- **The deployed plan is rendered again, not a new one:** a source change that waits is `sync`'s to bring, not the switch's.
- **SQL that people wrote is translated on the way there and taken from git on the way back.** Native SQL is not translated
  to Trino's. A file changed since the switch is named, and stops it.
- **Marts are proposed again for DuckDB.** They were approved as Trino's SQL; merging is a person's. On the way back they
  stay on DuckDB, which the Trino profile builds too.
- **`generate` and `sync` refuse a project whose `ekos.toml` alone was changed.** Its repository would keep Trino's marts and
  models, and the runner takes the project's word for whose SQL they are.

## Knowledge Captured

- An edit whose translation is the generated text no longer looks like an edit, and the way back lost it: what people had
  changed is read from the commit before the switch.
- `{{ config(meta={'a': {'b': 1}}, …) }}` has `}}` inside: an expression ends where its call does.
- A mart proposal's branch is named by the mart's content, not its engine: after the switch the old, merged branch was
  found again and nothing new was proposed. A branch without this engine's model is made anew now.
- dagster-dbt puts a model without `meta.dagster.group` in no group, so the generated job does not build it. The native code
  does the same.

## Open

- Pentaho and Talend packages keep a project on Trino, as before.
- `lakehouse cdc run` makes its tables ready through Trino; `switch` says so.
- Dashboards on marts in the Iceberg catalog must be pointed at the marts file by hand.
