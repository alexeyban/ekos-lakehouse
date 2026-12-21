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
clouds' secret stores mount them.

Tables can also be in Azure Data Lake Storage or Google Cloud Storage. The scheme is in their paths, so the warehouse, or the
catalog's, says which:

```toml
[storage]                       # abfss://container@account.dfs.core.windows.net/…
azure-account = "account"       # its container has a hierarchical namespace
azure-key-env = "AZURE_KEY"     # or azure-sas-env; or azure-tenant, azure-client and azure-client-secret-env
```

```toml
[storage]                       # gs://bucket/…
gcs-credentials-env = "GCS_KEY" # a variable with the service account's JSON key
```

Without these it is the machine's own identity, as for S3: a managed or a workload identity. The marts then read silver from
Parquet files that `ekos-lake` writes for the run, because DuckDB as we ship it does not sign in there. Azure was run
against a real account by key and by SAS token, not yet by an identity; Google's on an emulator.

## Install, image, Kubernetes

| | |
|---|---|
| One command | `lakehouse install --engine native` ([install.md](install.md)): the stack, a project, Dagster; about 750 MB of memory at rest |
| Static programs | `ekos-lakehouse-<version>-x86_64-unknown-linux-musl.tar.gz` of a release: `ekos-lake` and `ekos-lakehouse`, for any Linux. Not for an Oracle source, whose client library a static program cannot load |
| Image | `docker build -f deploy/image/Dockerfile -t ekos-lakehouse-native .`: both programs, Dagster and dbt-duckdb. The project is mounted at `/project`; Dagster is the default command, `ekos-lake serve` the SQL endpoint. Oracle's Instant Client goes to `/opt/oracle` |
| Kubernetes | the chart `deploy/helm/ekos-lakehouse`: Dagster with one volume for the project, and the endpoint. `sandbox.enabled=true` brings a storage and a catalog to try it. `deploy/e2e/native-k8s.sh <image>` runs all of it on a k3s of its own |

Dagster's page has no sign-in: the chart gives it no ingress. The chart writes `ekos.toml` and `lake.toml` from its values at
every start, so `lakehouse switch` and `catalog move` are for a checkout, with the result put into the values.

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

The whole way, with the people who query: [migrating-to-native.md](migrating-to-native.md).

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

## The same tables as the trino profile

`tools/equivalence` builds nothing: given a project built twice from one source and one plan, once by each profile, it
compares every table, the marts too, and plants a change that it has to find ([its README](../tools/equivalence/README.md)).
What it found on Pagila, LedgerSMB, iDempiere on PostgreSQL and on Oracle, and Dolibarr with ekos-cdc is in
`devlogs/devlog_74.md`.

## Measured

On one machine, iDempiere's 900 tables: a first build in 7 min 34 s and 3.8 GB at peak, against 2 h 53 min and
6.8 GB on the trino profile; at rest 0.8 GB against 3.6 GB; a first query 1 s after the services start, against 13 s.
How, and the rest, in `devlogs/devlog_75.md` and `tools/measure`.

## ekos-cdc

`lakehouse cdc run` makes the streamed tables with `ekos-lake` and gives ekos-cdc the catalog and storage of `lake.toml`.
After `lakehouse switch`, start it again: ekos-cdc keeps the configuration it started with, and its offsets stay where they
were, in the project's state.

## What it does not do yet

- Translated Pentaho and Talend packages: keep such a project on Trino. One with partitions (`dagster/etl.py`) is refused.
- `lakehouse cdc run` gives ekos-cdc the catalog and storage of `lake.toml`: an Iceberg REST catalog on S3. Not an embedded
  catalog, nor Azure's or Google's storage.
- A source engine of a private build needs `read_catalog` in its provider.
- Source columns without a reader: Oracle's `ROWID`, `UROWID` and `XMLTYPE`. Their table fails and is named.
