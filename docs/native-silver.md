# Silver on the native engine

`ekos-lake build` builds the dbt project EKOS generates, with no dbt and no Trino (EKOS RFC 0310). It is the same
project on disk: models, tests, history, sources. Only the SQL in it is the engine's own.

```toml
# ekos.toml: `lakehouse generate` then writes silver for this engine
[extensions.lakehouse.native]
enabled = true                  # bronze, deletes and reconciliation
silver = true
[extensions.lakehouse.gold]
engine = "duckdb"               # Trino's marts cannot be in a native project
```

```sh
ekos-lake build --project pipeline/dbt                    # models, tests, history; exit 1 when one fails
ekos-lake build --project pipeline/dbt --select +sales__orders --threads 8
ekos-lake translate --project old/dbt --to new/dbt        # a project written for Trino
ekos-lake maintain --table 'silver_*'                     # few files, few snapshots; --dry-run to look
```

`target/manifest.json` and `target/run_results.json` have dbt's fields, ids and edges: `lakehouse status`, the generated
documentation and EKOS read them. The compiled SQL is not in them: it holds the masking key.

`lakehouse build` runs it and records each model; the generated Dagster code calls that. See [native-engine.md](native-engine.md).

## What it builds

| | |
|---|---|
| `table`, `view` | the whole table in one snapshot. A `view` is built as a table: it has the rows of the last build |
| `incremental` | `append` (dbt-trino's default), `merge` with `unique_key`, `merge_update_columns`, `merge_exclude_columns`, `delete+insert` |
| snapshots | `timestamp` and `check`, `hard_deletes: invalidate`, in YAML or in a `{% snapshot %}` block |
| tests | `not_null`, `unique`, `accepted_values`, `relationships`, `ekos_unique_combination`, and queries in `tests/` |

A merge writes delete files when under a third of the rows change, and the table anew otherwise; `run_results.json`
says which, and why. Anything else (packages, hooks, seeds, other macros, a test's `where`) stops the run and is named.

A project whose `profile` is not `ekos_lake` is refused: Trino's SQL would run here, and some of it with other answers.

## Maintenance

`ekos-lake maintain` puts small files together, applies delete files, lets snapshots older than `--expire-days` (7) go but
for the last `--retain-last` (5), and removes files that belong to no snapshot and are older than `--orphan-days` (3; one
day at least). What a tag or another branch leads to stays. Run one maintenance at a time, and not with Trino's beside it.
