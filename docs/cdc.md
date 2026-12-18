# Streaming an Oracle, SQL Server, PostgreSQL, MySQL or MariaDB source into bronze with ekos-cdc

EKOS RFC 0303. For an Oracle source, `lakehouse plan` can propose a third load mode, `cdc`, next to
`full` and `incremental`. [ekos-cdc](https://github.com/alexeyban/ekos-cdc) then reads every insert,
update and delete from Oracle's redo log through LogMiner. It appends them to the same bronze tables a
batch load would fill, through its Iceberg sink. Silver, gold, reconciliation and the docs are
unchanged.

## What you need

- ekos-cdc 0.1 or later and Oracle Instant Client on `LD_LIBRARY_PATH` (ekos-cdc's README).
- A capture user in the container database (a common user, `C##…`). `lakehouse cdc preflight` prints
  every grant it lacks.
- The source in `ARCHIVELOG` mode with supplemental logging. The preflight prints that DBA script too:
  ekos-cdc changes nothing in the database itself.

## Configure

```toml
[extensions.lakehouse.cdc]
user = "C##EKOSCDC"            # the capture user
cdb-service = "XE"             # the container database's service, where LogMiner runs
pdb = "XEPDB1"                 # default: the service of the [[databases]] connect string
# password-env = "ORACLE_CDC_PASSWORD"   # the variable holding its password (the default)
# binary = "ekos-cdc"                    # default: on PATH
# signal-table = "CDC_SIGNAL.DBZ_SIGNAL" # EKOS RFC 0304: enables `lakehouse cdc resnapshot`
# quiesce-timeout-secs = 120             # how long reconcile waits for bronze to catch up
```

Host and port come from the `[[databases]]` entry `source-database` names. The Iceberg catalog and S3
settings come from `[extensions.lakehouse.gold]` and `s3-url`, with the same variable names: Polaris'
client id and secret, and the S3 key pair. Only variable names are written anywhere, never a value.

## Check, plan, generate

```bash
lakehouse cdc preflight          # the checks and the DBA script; "cdc can run" when all pass
lakehouse plan                   # "cdc proposed for N tables (ekos-cdc preflight passed)"
lakehouse generate               # writes cdc/<source>.properties with the pipeline
```

- **What the plan proposes.** When the preflight passes, every table with a primary key and no LOB
  column is proposed as `cdc`. The evidence names the mode it replaces. A table with a LOB column, or
  without a key, stays in its batch mode, and its notes say why: ekos-cdc 0.1 does not carry LOB values
  in a change.
- **When the preflight fails.** Every table keeps its batch mode and the plan names the failed checks.
- **Changing a table's mode.** In the extraction plan (step 5), `--cdc`, `--full` or `--incremental`
  moves a table to that mode.
- **What `generate` writes for a `cdc` table.** `create.sql` and `schema.sql`, as for an incremental
  table, but no `load.sql`, `watermark.sql` or `deletes.sql`. `cdc/<source>.properties` is ekos-cdc's
  configuration: Debezium keys, the table list, and the Iceberg sink set to
  `create.tables=false, evolve=ignore`, so the lakehouse keeps owning bronze's tables and columns.

## Run

```bash
lakehouse cdc run                # creates the tables, then runs ekos-cdc until it stops
lakehouse cdc status             # each table's committed position in bronze
```

`cdc run` first creates every CDC table's namespace and table and brings its columns to the plan. It
then starts ekos-cdc with the generated file and the run's state under the project's state directory:
`lakehouse/cdc/<source>.{offsets.json,history.jsonl,progress.jsonl}`.

1. **Snapshot.** ekos-cdc takes an initial snapshot. Each table's rows are committed to bronze in one
   Iceberg commit, as `_ekos_op = 'load'`.
2. **Streaming.** It then streams. Rows are committed every 10 seconds as `upsert` or `delete`, with
   the transaction's commit SCN in `_ekos_source_lsn`.
3. **Progress facts.** About once a minute the run records a `LakehouseCdcProgress` fact in the
   project's ledger: position, lag, events per table, never a row value.

Run it under a supervisor (systemd, a container restart policy). After a crash, `cdc run` resumes from
the stored offset, and no change is written to bronze twice: each table's commit records how far it got
(table property `ekos-cdc.progress`). An interrupted snapshot restarts at its own SCN.

The Dagster asset of a `cdc` table still runs. It creates the table and adds approved columns, loads
nothing, and reports and reconciles.

### A new column in the source

`lakehouse sync` adds a new nullable column to the plan and the generated code. Bronze gets it only when
`lakehouse cdc run` starts again or the table's Dagster asset runs. Until then ekos-cdc leaves the column's
values out, with one log line: `source columns bronze does not hold are left out`. **Those values are not sent
again later.**

1. Run `lakehouse sync`.
2. Restart `lakehouse cdc run` ("1 created or brought to the plan").
3. Only then let people fill in the new column.
4. Run `lakehouse reconcile --table SCHEMA.TABLE`. A dropped value shows as `diverged`.

To repair a diverged row, on Oracle with a `signal-table` use `lakehouse cdc resnapshot`. On the other engines,
change the row at the source: the event carries the whole row (on MySQL, saving the same values again writes
nothing to the binlog). `lakehouse reload` is for batch-loaded tables; a `cdc` table has no load that would run it.
Measured on Dolibarr (EKOS RFC 0325, 2026-12-18).

## Reconcile

`lakehouse reconcile` compares a `cdc` table like any other (V1–V3 with the planted control). It first
reads the source's current SCN and waits until ekos-cdc's stored offset reaches it. That offset is
written only after the sink committed, so the comparison sees every transaction committed before it
started.

## Measured

On the iDempiere testbed (Oracle XE 21c, 903 tables, 2026-12-16):
- **Plan.** 850 tables were proposed as `cdc`. 51 stayed batch (LOB columns or no key), and 2 were
  refused for 39- and 40-digit rates, as before.
- **iDempiere's web UI.** A sales invoice was created, changed and deleted in the UI. It appeared in
  bronze as `upsert`, `upsert`, `delete` about 15 seconds after each save, with the same commit SCNs
  ekos-cdc's Kafka sink published.
- **Reconciliation.** All 850 CDC tables were reconciled at V1–V3: 849 green (442 with rows, control
  fired). M_COST diverged because the plan measured its unconstrained `NUMBER`s at scale 0, and the
  iDempiere server's start then wrote 67.5. Bronze rounds to the planned scale, as a batch load's cast
  does, and reconciliation caught it.
- **Re-reading a table.** With `signal-table` set, `lakehouse cdc resnapshot --table SCHEMA.TABLE`
  reads it again while streaming goes on (an incremental snapshot, EKOS RFC 0304).

## SQL Server

EKOS RFC 0322. A SQL Server source (`source-engine = "sqlserver"`, README) streams through ekos-cdc's SQL
Server connector, which reads the change tables SQL Server's CDC fills (EKOS RFC 0305):

```toml
[extensions.lakehouse.cdc]
user = "ekoscdc"                          # the capture login
# password-env = "SQLSERVER_CDC_PASSWORD" # the variable holding its password (the default)
binary = "/path/to/ekos-cdc"
```

There is no container database and no signal table. Host, port and database come from the `[[databases]]` entry;
`?trust-server-certificate=true` in its connect string becomes `database.trustServerCertificate=true`.

- **Preflight.** `lakehouse cdc preflight` runs ekos-cdc's: CDC enabled on the database and on each table (with
  the enable script when it is not), SQL Server Agent running, and the login's grants (`SELECT` on the tables and on
  the `cdc` schema, `VIEW DEFINITION` for alias types).
- **What the plan proposes.** Every keyed table without a `geography`, `geometry`, `hierarchyid` or `sql_variant`
  column (types ekos-cdc does not carry). A table with one stays in its batch mode.
- **Reconcile.** It waits until ekos-cdc's stored `commit_lsn` reaches the source's `sys.fn_cdc_get_max_lsn()`.

Measured on AdventureWorks2022 (SQL Server 2022, Trino 483, 2026-12-17): 68 tables planned, none refused;
`cdc` proposed for 64, the 4 holding `hierarchyid` or `geography` stay `full`. The 64 snapshots were in bronze
in about 40 seconds; an order created, changed and deleted reached bronze at its commit LSNs; `lakehouse
reconcile` found 68 of 68 tables green at V1–V3 with the planted control fired on each.

## PostgreSQL

EKOS RFC 0307. A PostgreSQL source (the default `source-engine`) streams through ekos-cdc's PostgreSQL
connector, which reads a logical replication slot with `pgoutput`:

```toml
[extensions.lakehouse.cdc]
user = "pagila_cdc"                 # a role with REPLICATION and SELECT on the tables
# password-env = "PG_CDC_PASSWORD"  # the variable holding its password (the default)
binary = "/path/to/ekos-cdc"
```

Host, port and database come from `source` and `source-database`. The generated configuration names one slot
and one publication after the source (`<source>_ekos_cdc`, `publication.autocreate.mode=filtered`).

- **Preflight.** `wal_level=logical`, the role's `REPLICATION`, a free slot, the right to create the
  publication, `SELECT` and each table's replica identity (a table without a key needs `REPLICA IDENTITY
  FULL`: PostgreSQL refuses its updates and deletes while it is published). Least privilege: a DBA creates
  the publication for exactly the streamed tables; ekos-cdc then leaves it alone.
- **Partitioned tables** stream through their root: create the publication `WITH (publish_via_partition_root
  = true)`.
- **What the plan proposes.** Every keyed table, except one with a pgvector column (`vector`, `halfvec`,
  `sparsevec`: not recorded against Debezium yet) and one whose generated column the WAL does not carry — a
  virtual generated column (PostgreSQL 18's default) never, a stored one only with `publish_generated_columns
  = stored` on PostgreSQL 18. Those stay in their batch mode, with the preflight's reason in the plan's notes.
- **Arrays** land in bronze's list columns as they are.
- **Reconcile.** It waits until ekos-cdc's confirmed position reaches the source's `pg_current_wal_lsn()`. On a
  quiet source ekos-cdc moves its position with the server's keepalives, so the wait ends even when nothing
  captured changed.

Measured on Pagila (PostgreSQL 18.6, Trino 483, 2026-12-17): 16 tables planned, `cdc` proposed for 14 —
`film` keeps `full` (`length_hours` is a virtual generated column) and `film_embedding` too (pgvector). After
the snapshot, inserts, updates and hard deletes in two rounds — the partitioned `payment` included — reached
bronze; `lakehouse reconcile` found 16 of 16 tables green at V1–V3 with the planted control fired on each.

## MySQL and MariaDB

EKOS RFC 0306. A MySQL-engine source (`source-engine = "mysql"`) streams through ekos-cdc's MySQL or MariaDB
connector, which reads the binlog as a replica:

```toml
[extensions.lakehouse.cdc]
user = "sakila_cdc"                    # REPLICATION SLAVE, REPLICATION CLIENT, SELECT; RELOAD for the snapshot lock
# password-env = "MYSQL_CDC_PASSWORD"  # the variable holding its password (the default)
# flavor = "mariadb"                   # a MariaDB server: Debezium's MariaDB connector's output
binary = "/path/to/ekos-cdc"
```

Host and port come from the `[[databases]]` entry, the databases read from its `owners`. The generated
configuration gives ekos-cdc a replica id derived from the source's name (stable across runs) and streams
`bigint unsigned` in precise mode, since bronze holds it as `decimal(20,0)`.

- **Preflight.** The row-based binlog with full row images, no compressed transactions or partial JSON
  updates, the replication grants, `SELECT` on each table, and per table the columns ekos-cdc leaves out
  (spatial types, `VECTOR`): such a table stays in its batch mode, with the reason in the plan's notes.
  A server that does not match `flavor` is reported.
- **Reconcile** waits until ekos-cdc's stored position reaches the binlog's end (`SHOW BINARY LOG STATUS`): the
  lakehouse's read-only source role needs `REPLICATION CLIENT` (MariaDB: `BINLOG MONITOR`), which allows no
  writes. On a quiet source ekos-cdc moves its offset with the server's heartbeats.
- **Foreign-key cascades** are applied inside InnoDB and never reach the binlog: a child table changed only
  through `ON DELETE CASCADE` / `SET NULL` drifts from the source under any binlog reader. Keep such a table in
  a batch mode.

Measured on Sakila (2026-12-18): on MySQL 8.4 `lakehouse plan` proposed `cdc` for 15 of 16 tables (`address`
stays `full`: its `location` is geometry); on MariaDB 11.4 for all 16 (MariaDB's Trino connector does not
expose the geometry column, so bronze has none to miss). After the snapshot, streamed inserts, updates and hard
deletes — a multi-statement transaction and a savepoint rolled back among them — `lakehouse reconcile` found 16
of 16 tables green at V1–V3 with the planted control fired, on each server, bronze at the source's exact binlog
position.
