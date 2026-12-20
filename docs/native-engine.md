# The native engine

A project can build its lakehouse with `ekos-lake`, one program, in place of Trino and dbt-trino (EKOS RFC 0308). The
approved plan, the Iceberg tables and their contents are the same. The Trino profile stays, and is the default.

```toml
# ekos.toml
[extensions.lakehouse.native]
enabled = true                  # plan, sync, load, deletes, reconcile and doctor need no Trino
silver = true                   # silver's SQL is the engine's own, and the Dagster code calls these commands
# program = "ekos-lake"         # on PATH by default
# config = "lake.toml"          # relative to the project
[extensions.lakehouse.gold]
engine = "duckdb"               # Trino's marts cannot be in a native project
```

```toml
# lake.toml: where the tables are. A secret is named by its variable.
[catalog]
kind = "rest"                   # Polaris, Lakekeeper; or kind = "embedded", path = "c.db", warehouse = "/data/wh"
uri = "http://127.0.0.1:58181/api/catalog"
warehouse = "lakehouse"
client-id-env = "EKOS_LH_POLARIS_CLIENT_ID"
client-secret-env = "EKOS_LH_POLARIS_CLIENT_SECRET"
scope = "PRINCIPAL_ROLE:ALL"
[catalog.headers]
Polaris-Realm = "POLARIS"
[storage]
endpoint = "http://127.0.0.1:58333"
region = "us-east-1"
path-style = true
access-key-env = "AWS_ACCESS_KEY_ID"
secret-key-env = "AWS_SECRET_ACCESS_KEY"
[engine]
memory-limit-mb = 2048          # what needs more goes to disk
```

`lakehouse generate` then writes the pipeline repository for it. `lakehouse doctor` opens the lake and the source.

## The steps

| | |
|---|---|
| `lakehouse sync` | as on Trino: safe schema changes committed, the others proposed |
| `lakehouse load` | every table of the plan read from its source, rows gone there marked (with the mass-delete guard), compared with the source, recorded. `--table` for some |
| `lakehouse build` | silver's models, history and tests, recorded. `--select` for some, `--list` to look |
| `lakehouse gold publish` | the marts' file, replaced only when it agrees with silver |
| `lakehouse maintain` | small files together, old snapshots and files of none away; only this project's tables |

Each is one command with an exit code, so cron or any other scheduler can run them. A table that fails leaves the others
loaded, and its own rows as they were. `--json` gives a line for each table.

`lakehouse reload --table` has the next load read a table whole; its old rows stay in the earlier snapshots, and no
reader sees it empty. Maintenance waits for a running load or build of the same repository, and they for it.

## Dagster

`pipeline/dagster/definitions.py` calls these commands and nothing else. The asset keys are those of the Trino profile, so
an asset's history goes on. Bronze is one step for all tables and silver another: each works on several tables at a time,
and a project of 849 tables does not start 849 processes. Select an asset to run it alone.

```sh
EKOS_LH_PROJECT=$PWD EKOS_LAKEHOUSE_BIN=$(which ekos-lakehouse) EKOS_LAKE_BIN=$(which ekos-lake) EKOS_LH_DAGSTER_MEMORY=3g \
  docker compose -f deploy/docker-compose.lakehouse.yml --profile orchestrator up -d lh-dagster
```

Give the container the variables that `ekos.toml` and `lake.toml` name. For an Oracle source, also Instant Client.

## What it does not do yet

- Translated Pentaho and Talend packages: keep such a project on Trino. One with partitions (`dagster/etl.py`) is refused.
- `lakehouse cdc run` prepares bronze through Trino.
- A source engine of a private build needs `read_catalog` in its provider.
- Source columns without a reader: MySQL's spatial types; Oracle's `ROWID`, `UROWID` and `XMLTYPE`. Their table fails and is named.
