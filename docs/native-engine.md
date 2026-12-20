# The native engine

A project can build its lakehouse with `ekos-lake`, one program, in place of Trino and dbt-trino (EKOS RFC 0308). The
approved plan, the Iceberg tables and their contents are the same. The Trino profile stays, and is the default.

```toml
# ekos.toml
[extensions.lakehouse]
engine = "native"               # ekos-lake for bronze and silver, DuckDB for the marts; "trino" is the default
# [extensions.lakehouse.native]
# program = "ekos-lake"         # on PATH by default
# config = "lake.toml"          # relative to the project
```

```toml
# lake.toml: where the tables are. A secret is named by its variable.
[catalog]
kind = "rest"                   # Lakekeeper, Polaris, or another Iceberg REST catalog
name = "lakekeeper"             # what a moved table is marked with; see below
uri = "http://127.0.0.1:58191/catalog"
warehouse = "lakehouse"
[storage]
endpoint = "http://127.0.0.1:58334"
region = "us-east-1"
path-style = true
access-key-env = "AWS_ACCESS_KEY_ID"        # without the two keys: the machine's own identity
secret-key-env = "AWS_SECRET_ACCESS_KEY"
[engine]
memory-limit-mb = 2048          # what needs more goes to disk
```

`docker compose -f deploy/docker-compose.native.yml up -d` starts what this names: RustFS for the files, Lakekeeper for the
catalog. Both are on loopback with sandbox keys, and Lakekeeper asks for no sign-in: anywhere else give it an OpenID provider.

`lakehouse generate` then writes the pipeline repository for it. `lakehouse doctor` opens the lake and the source.
`[extensions.lakehouse.native] enabled = true` without `engine` takes bronze alone to `ekos-lake`; silver stays with Trino.

## Other places for the tables

```toml
[catalog]                       # no service at all: names in one file, tables in a directory
kind = "embedded"
path = "/data/lake/catalog.db"
warehouse = "/data/lake/tables" # or s3://bucket/prefix, with [storage]
```

With `url-env = "LAKE_DB"` in place of `path` the names are in a PostgreSQL database, whose URL that variable holds, and several
machines can write. The connection has no TLS: keep it on a private network.

```toml
[catalog]                       # the Polaris of deploy/docker-compose.lakehouse.yml
kind = "rest"
uri = "http://127.0.0.1:58181/api/catalog"
warehouse = "lakehouse"
client-id-env = "EKOS_LH_POLARIS_CLIENT_ID"
client-secret-env = "EKOS_LH_POLARIS_CLIENT_SECRET"
scope = "PRINCIPAL_ROLE:ALL"
[catalog.headers]
Polaris-Realm = "POLARIS"
```

A secret whose variable is not set is read from the file of that name in `EKOS_SECRETS_DIR`, where Kubernetes and the
clouds' secret stores mount them. Azure Blob and GCS are not supported yet.

## Another catalog for tables that are there

```sh
# new.toml is a lake.toml of the new catalog, with a `name` in its [catalog]
ekos-lakehouse lakehouse catalog move --to new.toml                       # which tables would go; changes nothing
ekos-lakehouse lakehouse catalog move --to new.toml --apply               # the same storage: names only
ekos-lakehouse lakehouse catalog move --to new.toml --copy-files --apply  # another storage: the files too, to the same paths
```

No data is rewritten, and history stays. The project's `lake.toml` is then the new one, the old one beside it. Each table carries
the name of its catalog (`ekos.catalog`), and `ekos-lake` refuses to write it through any other: two catalogs that write one
table lose each other's rows. **Trino, Spark and ekos-cdc do not look at that name:** stop them first, and point them at the new
catalog after. `--forget` takes the names out of the old one, so that nobody reads the tables as they were; the files stay. A
table that cannot go stays with the old catalog, and the command can be run again. Moving back is the same command; the old
catalog needs a `name` for it.

## A project that runs on Trino

```sh
ekos-lakehouse lakehouse switch native            # what would change, and what is in the way; changes nothing
ekos-lakehouse lakehouse switch native --apply    # ekos.toml, lake.toml when there is none, one commit of the repository
ekos-lakehouse lakehouse run --wait               # the next run goes on from the same tables
ekos-lakehouse lakehouse switch trino --apply     # and back
```

The deployed plan is kept, so no change of the source comes in with the switch, and no table is loaded anew. The dry run
makes the change on a clone of the repository, has `ekos-lake` read the project and a row of every table, and reads the
source without Trino. Then it says:

- **SQL that people wrote**, a model of their own or a generated one they edited, is put into the engine's SQL. On the way
  back it is as it was, unless it was changed since: then it is named, and nothing is done.
- **Marts that Trino built** are proposed again from their descriptions, for DuckDB. Merging them is yours, as ever. The old
  tables stay in the catalog and get no new rows: point dashboards at the marts file. On the way back the marts stay on DuckDB.
- **In the way** are: changes not committed, open mart proposals, translated Pentaho or Talend packages, bronze or Dagster
  files edited by hand, SQL with no native form, columns without a reader, and a lake or a source that does not answer.

Let no run be going when you switch. `generate` and `sync` refuse a project whose `ekos.toml` was changed to the other engine by
hand, because SQL of the old one would stay in the repository and some of it would run.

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
- `lakehouse cdc run` makes its tables ready through Trino: keep `trino-url` and Trino for it.
- A source engine of a private build needs `read_catalog` in its provider.
- Source columns without a reader: MySQL's spatial types; Oracle's `ROWID`, `UROWID` and `XMLTYPE`. Their table fails and is named.
