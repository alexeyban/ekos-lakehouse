# EKOS Lakehouse

Generated, maintained medallion pipelines from a PostgreSQL, Oracle, SQL Server, MySQL or MariaDB database into
Apache Iceberg tables, on either of two engines:

| | `trino` profile (the default) | `native` profile (new in 0.2.0) |
|---|---|---|
| Engine | Trino 483 | **`ekos-lake`**: Apache DataFusion + iceberg-rust, one Rust program |
| Iceberg catalog | Apache Polaris | **Lakekeeper**, or an embedded catalog (SQLite / the project's PostgreSQL), or any REST catalog |
| Storage | any S3 store (SeaweedFS in the sandbox) | **RustFS**, S3, Azure Data Lake Storage, Google Cloud Storage, a local directory |
| Silver | dbt-trino | `ekos-lake`'s runner for the dbt EKOS generates (the same project files) |
| SQL for people | Trino | `ekos-lake serve`: the PostgreSQL wire protocol and Arrow Flight SQL, with roles |
| Change capture | [ekos-cdc](https://github.com/alexeyban/ekos-cdc) | ekos-cdc |
| Marts, orchestration | DuckDB, Dagster | DuckDB, Dagster |

EKOS Lakehouse is an extension of [EKOS](https://github.com/alexeyban/EKOS), the compiler for
enterprise knowledge. EKOS reads the source, compiles it into evidence-backed knowledge, and
from that knowledge this extension generates pipeline code into a Git repository you own. The engine (Trino or `ekos-lake`) moves
rows, Dagster schedules runs, and people approve what is lossy, breaking or business-facing.

**Status: release 0.2.0 (2026-12-21); all six milestones of RFC 0190's v1 plan are built (M0–M5), and Phase 4 of the Data Platform program adds the native profile.** The design is
[RFC 0190](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0190-lakehouse.md), bronze is
[RFC 0192](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0192-lakehouse-bronze.md).
A PostgreSQL source lands in Iceberg bronze tables on a schedule, every table is reconciled
against its source on every run, and a generated dbt-trino project builds tested silver tables
([RFC 0193](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0193-lakehouse-silver.md)).
Source schema changes are classified and either applied or proposed as branches with their
impact ([RFC 0194](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0194-lakehouse-schema-changes.md)).
Gold marts are drafted from written descriptions, with every term resolved or asked back and
nothing invented ([RFC 0195](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0195-lakehouse-gold.md)).
Health per table and layer, alerts, OpenTelemetry metrics and MCP tools for agents
([RFC 0196](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0196-lakehouse-monitoring.md)).
Pentaho (Kettle) packages are translated into silver and gold dbt models, every step labelled
exact, rewritten, llm-drafted or gap, JavaScript and Java steps included, proposed on a branch
([RFC 0200](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0200-pentaho-to-lakehouse-dbt.md);
[docs/pentaho.md](docs/pentaho.md)).
An Oracle database is a source too: catalog, type map and reconciliation behind one source-engine seam
([RFC 0216](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0216-lakehouse-source-engine-oracle.md)),
and so are SQL Server
([RFC 0322](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0322-lakehouse-sqlserver-source.md))
and MySQL / MariaDB
([RFC 0323](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0323-mysql-dialect-stored-programs-ddl-replay.md)).
An Oracle source can also be streamed: where [ekos-cdc](https://github.com/alexeyban/ekos-cdc)'s
preflight passes, the plan proposes the `cdc` load mode, ekos-cdc writes every change from the redo
log into the same bronze tables, and reconciliation waits for it to catch up
([RFC 0303](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0303-cdc-into-bronze.md);
[docs/cdc.md](docs/cdc.md)).

## The native engine, without a JVM

![The native lakehouse: source, ekos-cdc, Iceberg on Lakekeeper and RustFS, ekos-lake, consumers, with EKOS underneath](docs/images/native/native-lakehouse-stack.png)

`ekos-lake` loads bronze, builds silver and history, maintains the tables (compaction, snapshot expiry, orphan files)
and serves them, from the same approved plan as the Trino profile. The control plane (`ekos-lakehouse`) decides and
checks; `ekos-lake` only moves rows, and the two talk over JSON lines, so the control plane links neither DataFusion nor
iceberg-rust. The generated SQL keeps Trino's meaning: a whitelist rewrite refuses any construct it has no rule for, and
the engine's functions give Trino's values, types and errors, held to answers recorded from Trino (199 expressions,
1,445 pairs of numeric types). Design: EKOS RFCs
[0308](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0308-native-engine.md) (engine),
[0309](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0309-native-catalog-and-storage.md) (catalog and storage),
[0310](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0310-native-model-runner.md) (silver runner),
[0311](https://github.com/alexeyban/EKOS/blob/main/ekos/docs/rfcs/0311-sql-endpoint.md) (SQL endpoint). Guide:
[docs/native-engine.md](docs/native-engine.md).

**The same tables.** Both profiles built one frozen source and `tools/equivalence` compared definitions, V1–V3 on each
engine and crossed, and every column row by row, with a planted change that must be found: Pagila (33 tables),
LedgerSMB (335), iDempiere on PostgreSQL (1,801, full and incremental) and on Oracle (1,807), Dolibarr on MySQL through
ekos-cdc (883) were equal, apart from two accepted differences listed with their reason.

**Measured on one host** (AMD Ryzen 5 5600H, 62 GB; `tools/measure`, devlog 75):

![Trino profile against native profile: memory, cold start, builds, maintenance, TPC-H, disk](docs/images/native/native-lakehouse-measured.png)

Most of the difference is not engine against engine: the Trino profile runs one Dagster step, a Python process, per
table, and the native one five steps per run.

![Dagster: 444 steps per run against 5](docs/images/native/native-lakehouse-steps.png)

Engine against engine it is mixed: TPC-H SF1 sums to 12.6 s against 15.3 s with the same rows from all 22 queries, but
Trino wins 6 of them and is up to 2.4 times faster at a join, a distinct count and grouping over 5,000,000 rows. Native
data is larger on disk after maintenance (28.6 against 18.1 MB on iDempiere).

**Moving a project.** `lakehouse switch native` is a dry run on a clone; `--apply` is one commit, and `switch trino
--apply` goes back. `ekos-lakehouse lakehouse catalog move --to <lake.toml> --copy-files --apply` re-registers the tables
in another catalog and copies their files without rewriting a row (880 Dolibarr tables in 22 s). ekos-cdc keeps its offsets.
[docs/migrating-to-native.md](docs/migrating-to-native.md) has every step.

**Not on the native profile yet:** Pentaho and Talend packages (constructs such as `UNNEST` and arrays are not
supported), Oracle `ROWID`, `UROWID` and `XMLTYPE`, and managed identities on Azure and Google. The container image
(`deploy/image`) and the Helm chart are built, the image is not on a registry yet.

**Where EKOS fits.** EKOS compiles the application's code and live catalog into an evidence-backed ledger; the plan
comes from it, and every run, reconciliation and test on either engine goes back into it as a fact. So `lakehouse
trace` follows a number on a chart through the mart, silver, bronze and the source column to the code that writes it.

![EKOS around the lakehouse](docs/images/native/native-lakehouse-ekos.png)

## Install

On Linux x86_64 with Docker:

```bash
curl -fsSL https://raw.githubusercontent.com/alexeyban/ekos-lakehouse/main/install.sh | sh
```

One command installs the program, starts the stack, creates a sample project, runs its pipeline
once and opens the web console on its **Lakehouse** tab. For your own database add
`-s -- --source host:5432/db --source-user reader` (password in `EKOS_LH_SOURCE_PASSWORD`); for the native
profile, `-s -- --engine native`.
**[docs/install.md](docs/install.md)** says what it changes and how to remove it;
**[docs/console.md](docs/console.md)** describes the tab.

To do each step yourself instead: **[docs/quickstart.md](docs/quickstart.md)** — your PostgreSQL
database to monitored Iceberg tables. Then the [runbook](docs/runbook.md) and
[troubleshooting](docs/troubleshooting.md).

![The Lakehouse tab of the EKOS console](docs/console.png)

## Build

From source (any platform Rust and Docker run on; a release package is Linux x86_64 only). The
`[patch]` block in `Cargo.toml` builds against a sibling EKOS checkout when it is uncommented:

```bash
git clone https://github.com/alexeyban/EKOS ../EKOS
cargo build
./target/debug/ekos-lakehouse --help
./target/debug/ekos-lake --help        # the native engine
```

Oracle sources need `cargo build --features oracle`: the driver compiles with a C compiler and loads
Oracle Instant Client from `LD_LIBRARY_PATH` at run time.

The binary is `ekos-lakehouse`, not `ekos`, so it never shadows a plain EKOS install. Every EKOS
command works from it; the Lakehouse commands are under `ekos-lakehouse lakehouse …`.

## Configure

Settings live in the project's `ekos.toml`, in their own table. Credentials never go here.

```toml
[extensions.lakehouse]
trino-url          = "http://127.0.0.1:58080"
polaris-health-url = "http://127.0.0.1:58182/q/health"
s3-url             = "http://127.0.0.1:58333"
dagster-url        = "http://127.0.0.1:53000"
source             = "127.0.0.1:55433"
```

```toml
source-database     = "pagila"
source-user         = "ekos"
source-password-env = "EKOS_LH_PG_PASSWORD"     # the variable's name, never the password
source-catalog      = "pagila"                  # the Trino catalog that reads the source
bronze-schedule     = "0 * * * *"

[extensions.lakehouse.watermarks]
"public.film" = "last_update"     # used only when a BEFORE UPDATE trigger proves it
```

With `require-signoff = true`, `generate`, `sync` and `gold draft` refuse to run until every
review subject of the source model (scope, PII, conflicts, identity, write behaviour, glossary)
has a valid sign-off in EKOS (`ekos signoff approve`, EKOS RFC 0213); the refusal names each
subject that is not signed, stale or revoked. `ekos-lakehouse workflow status` shows the seven
steps: EKOS reports analysis and review, this extension documentation, requirements (gold marts),
extraction (synced tables), bronze/silver and marts (latest run per table).

```bash
ekos-lakehouse lakehouse doctor          # which services answer; --json for a program
ekos-lakehouse lakehouse plan            # each table's mode, mappings and refusals
ekos-lakehouse lakehouse generate        # SQL + lakehouse.lock.json + Dagster project → pipeline/
ekos-lakehouse lakehouse reconcile       # V1–V3 with a planted control, recorded in the ledger
ekos-lakehouse lakehouse check --lint    # lineage, test/doc coverage, drift, sqlfluff
ekos-lakehouse lakehouse sync            # source changes: safe ones committed, the rest proposed
ekos-lakehouse lakehouse reload --table public.rental   # next load empties bronze and loads every row
ekos-lakehouse lakehouse gold draft marts/revenue.md   # a mart from a description, or questions
ekos-lakehouse lakehouse pentaho scan    # Kettle packages: transformations, jobs, steps, links
ekos-lakehouse lakehouse pentaho translate etl   # silver + gold dbt models on a proposal branch
ekos-lakehouse lakehouse pentaho report --package etl   # per model and step: fidelity, gaps, SQL
ekos-lakehouse lakehouse talend scan     # Talend projects under the sources (EKOS RFC 0268)
ekos-lakehouse lakehouse talend translate <project>   # silver + gold dbt models (and snapshots) on a proposal branch
ekos-lakehouse lakehouse talend translate <project> --locale fr_FR   # the JVM locale: week numbers, month names
ekos-lakehouse lakehouse talend translate <project> --faithful jLoad   # no pattern recognition for this job
ekos-lakehouse lakehouse talend translate <project> --allow-metered    # a paid model drafts the gaps (Ollama: no flag)
ekos-lakehouse lakehouse talend report --talend-project <project>   # the latest translation, for the console
ekos-lakehouse lakehouse talend build-inventory <project>   # per job: jar, classes, generated Java, or .item only
ekos-lakehouse lakehouse talend plan-verify <project>       # a starting sandbox plan (jobs in tRunJob order)
ekos-lakehouse lakehouse talend verify <project> --run <dir> --trino-url http://127.0.0.1:58110 --locale fr_FR
                                         # compare the models with what the project's own jobs wrote
```

`verify` reads a run of `scripts/talend-sandbox/run.py`, which executes the project's jobs on Linux in a Docker
sandbox with no route out (EKOS RFC 0284; `run.sh` runs the same jobs in the Windows VM of RFC 0268 phase 3). The
jobs are third-party code, never run on a developer machine. They are built without the Studio when the project
ships jars or the Java its Studio generated; a project of `.item` files only goes through the Studio's own code
generator, run headless (`codegen.py`). A plan's `runs` add a second run on changed inputs, which `verify`
compares with each model's incremental build. See [docs/talend-verify.md](docs/talend-verify.md).

Run-time values and run order (EKOS RFC 0285) become the lakehouse's own: a Talend context variable or a Kettle
`${VARIABLE}` is a dbt var read through the `ekos_var` macro (a typed literal, its default the job's); a folder
named by the run's day is a daily Dagster partition, a `tFlowToIterate` into a child job a dynamic one; plumbing
such as `tContextLoad` or Block until steps finish is counted `orchestrated`. Each package lists them in
`orchestration/<package>.yml`. See [docs/etl-orchestration.md](docs/etl-orchestration.md).

Semi-structured steps (EKOS RFC 0286) are relational now: Kettle Split field to rows, Field splitter, Row
normaliser and denormaliser, Data validator, Generate random value; Talend `tNormalize`, `tDenormalize`,
`tExtractDelimitedFields`; MySQL's `group_concat`. Each was proven against the original engine by a **probe**:
the sandbox captures one step's output rows and the verifier compares them with that step's translation
(Kettle's own samples and Packt's Talend jobs; `group_concat` against MySQL itself).

`lakehouse migration evidence` writes the customer evidence pack for a project: one HTML page and a JSON file
built from ledger facts only, with a job proven by execution only when its verification run says so, plus
`migration answer` and `migration sign-off` for a person's decisions. See [docs/evidence-pack.md](docs/evidence-pack.md).

`lakehouse migrate run <talend|pentaho> <project>` (EKOS RFC 0288) is the whole workflow in one command:
- **Steps:** it compiles the ledger, translates, writes the sandbox plan, verifies a sandbox run (`--run`) and
  writes the evidence pack.
- **Resuming:** every step's state comes from what already exists, so a rerun starts where it stopped.
- **Stops:** it stops where a person has to act (a plan to review, a question that blocks sign-off), naming the
  command.
- **Where:** `migrate status` shows the same in the terminal, in the console's Migration tab, and to agents
  (`ekos_migration_status`, `ekos_migration_evidence`).
- **Public packs:** [docs/demos](docs/demos/README.md).

Generic JDBC components (`tJDBCInput`, `tJDBCOutput`, `tJDBCRow`) read the engine from their URL or driver class;
a URL taken from a context variable's default makes the model `rewritten`, with a note that a run can pass
another. A custom routine called in an expression is inlined from its source when its body is guards, locals and
one `return` (a rethrowing `try` allowed), with `Calendar` truncation, `FastDateParser` parsing and `Date`
millisecond arithmetic recognised; anything else stays a gap naming the statement it stops at. A `tDBRow` holding
several statements becomes one statement node each, in order. `crates/talend-rel/tests/routines_live.rs` runs each
lowered routine against the routine's own Java (EKOS RFC 0283).

A gold mart starts as a committed description:

```markdown
---
mart: receivables_by_customer_month
grain: [customer, month]
dimensions:
  customer: entity_credit_account.meta_number
  month: month of transactions.transdate
measures:
  invoiced: sum of ar.amount_bc
  average_invoice: the amount_bc total divided by the number of invoices
filters:
  - transactions.approved is true
---
What each customer was invoiced per month.
```

Every term must resolve to a silver column, or it comes back as a question. Prose terms are
drafted by a local model (`gold-model`, Ollama) and must state nothing the description does not
and run on Trino; a prose term names at least one column of the tables the mart reads (else it
is asked back), and its draft is one expression over the columns it names. A table the mart can
reach along more than one foreign-key path is asked about: name the column on the path you mean.
The mart is proposed on a branch with grain and reconciliation tests.

`sync` commits a new table, a new nullable column and a widened type (also one in the source alone,
`varchar(40)` → `varchar(60)`) on the pipeline repository's branch; a rename, a drop, a narrowed type, a new
required column, a key change or a changed watermark trigger becomes a branch `ekos/change/<table>/<id>` with
`proposals/<id>.md` (the change, its evidence, and its impact: the silver models, columns and tests it reaches
read from the model YAML, the gold mart terms that read it, and the dashboard charts that read those marts —
EKOS RFC 0260). Silver has one YAML per model and the lock is not in `.generated.json`, so two proposals merge
one after the other without a conflict.
Merging the branch is the approval; a merged rename renames the bronze column in place, so the
rows already loaded keep their values. With `git-remote = "origin"` the branch is pushed and a
pull request opened with `gh` (signed in, with rights on the repository); `sync` then starts by
fast-forwarding from the remote, so a request merged there resumes its table on the next run,
pushes the safe changes it commits, and removes merged proposal branches from the remote.
`[extensions.lakehouse.policy]` changes a class's action.

Masking and history are opt-in, by a person:

```toml
[extensions.lakehouse]
history = ["public.customer"]            # SCD2 snapshot in silver

[extensions.lakehouse.pii]
"public.customer.email" = "hmac"         # key from EKOS_LH_PII_KEY
"public.staff.password" = "null"
```

The source's Trino catalog needs `postgresql.array-mapping=AS_ARRAY` and
`unsupported-type-handling=CONVERT_TO_VARCHAR`: with the defaults the connector silently drops
columns of types it does not map. A table whose column the connector does not expose is refused.

### An Oracle source

The connection is the project's `[[databases]]` entry, the one EKOS reads the catalog through (steps 1–3), so the
password stays where the console's Sources page put it:

```toml
[[databases]]
name = "erp"
kind = "oracle"
connect = "db-host:1521/ORCLPDB1"
user = "ekos_ro"                     # read-only
password-env = "ERP_DB_PASSWORD"
owners = ["ADEMPIERE"]

[extensions.lakehouse]
source-engine   = "oracle"
source-database = "erp"              # the [[databases]] entry
source-catalog  = "erp"              # a Trino `oracle` catalog over the same database
```

The Trino catalog needs `unsupported-type-handling=CONVERT_TO_VARCHAR` (see
`deploy/trino/catalog/idempiere.properties`). Names keep Oracle's case (`ADEMPIERE.C_ORDER`); Trino folds them. The
type map: integer `NUMBER(p,0)` → `integer`/`bigint`, `NUMBER(p,s)` → `decimal(p,s)`, an unconstrained `NUMBER` →
`decimal(38,s)` at the scale its data uses (scale 10 when it holds no values yet), `DATE` → `timestamp(6)` (it has a
time), `CHAR` keeps its padding, LOBs land but are not compared, and `LONG`, `TIMESTAMP(p > 6)` and numbers wider
than 38 digits are refused with the reason. Reconciliation reads Oracle directly and needs an AL32UTF8 database. A
watermark is proven by a `BEFORE … FOR EACH ROW` update trigger that assigns `:NEW.<column>`; without one a table
loads in full.

### A SQL Server source

EKOS RFC 0322. As for Oracle, the connection is the project's `[[databases]]` entry:

```toml
[[databases]]
name = "aw"
kind = "sqlserver"
connect = "db-host:1433/AdventureWorks2022"   # ?trust-server-certificate=true for a self-signed one
user = "ekos_ro"                              # db_datareader + VIEW DEFINITION
password-env = "AW_DB_PASSWORD"
owners = ["Sales", "Person", "Production"]

[extensions.lakehouse]
source-engine   = "sqlserver"
source-database = "aw"
source-catalog  = "aw"               # a Trino `sqlserver` catalog over the same database
```

The Trino catalog needs `unsupported-type-handling=CONVERT_TO_VARCHAR` (see
`deploy/trino/catalog/adventureworks.properties`). Names keep SQL Server's spelling; an alias type is its base
type. The type map: `tinyint`/`smallint`/`int` → `integer`, `money` → `decimal(19,4)`, `nchar(n)` keeps its
padding, `uniqueidentifier` → `varchar` compared as a UUID, `datetime` → `timestamp(6)`, `datetimeoffset` → an
instant, `hierarchyid` and the spatial types → their binary form, and `sql_variant` is refused. A precision-7
date-time (100 ns) lands only where the data was measured not to use the seventh digit. Reconciliation reads SQL
Server directly through a session whose every statement is rolled back; its canonical form is UTF-8 `varchar` with
a binary collation, so it needs SQL Server 2019 or later. The login's rights prove it cannot write. With
`[extensions.lakehouse.cdc] user`, `lakehouse plan` proposes `cdc` for every keyed table without a `geography`,
`geometry`, `hierarchyid` or `sql_variant` column, through ekos-cdc's SQL Server connector ([docs/cdc.md](docs/cdc.md)).

A PostgreSQL source streams the same way through ekos-cdc's PostgreSQL connector (EKOS RFC 0307): with
`[extensions.lakehouse.cdc] user` (a role with `REPLICATION`), `lakehouse plan` proposes `cdc` for every keyed table
without a pgvector column or a generated column the WAL does not carry ([docs/cdc.md](docs/cdc.md#postgresql)).
MySQL and MariaDB sources stream through ekos-cdc's binlog connectors (EKOS RFC 0306): every keyed table without a
spatial or `VECTOR` column ([docs/cdc.md](docs/cdc.md#mysql-and-mariadb)).

### A MySQL or MariaDB source

EKOS RFC 0323. The connection is the project's `[[databases]]` entry; its owners are databases:

```toml
[[databases]]
name = "shop"
kind = "mysql"                       # also for MariaDB
connect = "db-host:3306"
user = "ekos_ro"                     # SELECT, SHOW VIEW, SHOW DATABASES, PROCESS
password-env = "SHOP_DB_PASSWORD"
owners = ["shop"]

[extensions.lakehouse]
source-engine   = "mysql"
source-database = "shop"
source-catalog  = "shop"             # a Trino `mysql` (or `mariadb`) catalog over the same server
```

The Trino catalog needs `unsupported-type-handling=CONVERT_TO_VARCHAR` (see
`deploy/trino/catalog/sakila.properties`). The type map: signed integers up to `int` → `integer`, `int
unsigned` → `bigint`, `bigint unsigned` → `decimal(20,0)`, `tinyint(1)` stays a number in bronze, `decimal`
up to 38 digits as itself and its exact text beyond, `ENUM` / `SET` → their label, `JSON` → text (not compared:
the engines space it differently), `datetime` → `timestamp(6)`, `timestamp` → an instant (read as UTC through the
MariaDB connector, which drops the zone: right for a server in UTC), `YEAR` → `integer`, the spatial types → their
bytes, `bit(n > 1)` refused. A column the server maintains with `ON UPDATE CURRENT_TIMESTAMP` proves itself as a
watermark: declared in `[extensions.lakehouse.watermarks]`, its table loads incrementally. Reconciliation reads
MySQL directly in one read-only transaction (UTC); its canonical form is `utf8mb4` with a binary collation. The
user's grants prove it cannot write. Sakila: 16 of 16 tables reconcile green with the control on MySQL 8.4 and
MariaDB 11.4. The `cdc` load mode for MySQL comes with ekos-cdc's MySQL connector.

### Incremental loads and deletes from write behaviour

When EKOS has compiled the application's code (RFC 0212 write-behaviour facts), name the column the application sets
on every write:

```toml
[extensions.lakehouse]
application-watermark = "UPDATED"
mass-delete-percent   = 5        # default; and mass-delete-rows = 10000
delete-audit-days     = 7        # default
[extensions.lakehouse.purge-policy]
"ADEMPIERE.AD_PINSTANCE_LOG" = "propagate"   # default for a purge-only table: retain
```

A table loads incrementally on it when the code always sets it (update class `po_only` or `raw_sql_sets_updated`)
and the table has a primary key. Its deletes are then found by `lakehouse deletes --table T`, which the orchestrator
runs after each load: key buckets compared on both sides, keys read only where a bucket differs, tombstones in bronze,
counts in the ledger. When more than the guard's share of keys vanishes at once nothing is applied and the run fails
until `lakehouse deletes --table T --accept`. Tables the code never hard-deletes are audited every `delete-audit-days`
instead of every run.

### The extraction plan, reviewed and approved (EKOS RFC 0226)

`lakehouse plan` applies the decisions of EKOS's review (step 3) from every subject with a valid sign-off: tables out
of scope are not planned, confirmed PII columns are masked in silver (`hash` → HMAC, `redact` → NULL; `ekos.toml`'s
`pii` entries win), and write-behaviour overrides change a table's mode and delete plan. The result is saved as the
proposal in the project's state directory.

```bash
ekos-lakehouse lakehouse extraction show [--table ADEMPIERE.C_ORDER] [--json]
ekos-lakehouse lakehouse extraction change --table C_BPARTNER --full --reason "reload nightly for now"
ekos-lakehouse lakehouse extraction change --table A_ASSET --incremental --reason "the raw update is an upgrade script"
ekos-lakehouse lakehouse extraction change --table C_BPARTNER --undo
ekos-lakehouse lakehouse extraction approve --note "first review"
ekos-lakehouse lakehouse extraction approve --table adempiere.xx_loyalty_txn --note "the new table only"
```

A change (mode, `--deletes-every-run`/`--deletes-audit`, `--keep-purged`/`--remove-purged`) keeps who made it and why,
and is applied to every later plan; one that no longer fits is shown as stale. Loading incrementally against the facts
needs a reason. Approval records a `LakehouseApproval` fact with the plan's digest. With

```toml
[extensions.lakehouse]
require-plan-approval = true
```

`generate` builds only the approved plan; when the source, step 3 or a change has moved since, it refuses and names the
tables. `approve --table` (EKOS RFC 0260 X5) approves single tables on top of the last approval: `generate` then
builds those, keeps the deployed version of a table whose change is not approved and leaves an unapproved new table
out, naming each (`held:`); a change of the plan's settings still needs the whole plan approved. The console's
**Extraction** page does all of this, with a reason typed beside each change.

What the plan and `sync` do with tables step 3 has not covered (EKOS RFC 0260 §2.5):

- a table the source user may not read (no `SELECT`) is refused in the plan with the reason, instead of failing the read;
- with the scope sign-off stale, the plan keeps the deployed plan's tables until it is signed again;
- a table the signed review never saw (a customization's new table) waits outside the scope;
- under `require-plan-approval`, `sync` lists new tables as `waiting` instead of adding them: plan, approve, generate.

`generate`, a `sync` that committed, and `lakehouse run` reload Dagster's code location when the pipeline repository's
`HEAD` is not the commit Dagster last loaded.

### Silver from the source model (EKOS RFC 0227)

Silver reads what the source and EKOS know about each column:

| The column is… | Evidence | Silver |
|---|---|---|
| a `Y`/`N` flag | a check constraint `c IN ('Y','N')`, or the application model's `boolean` accessor on a one-character column | `boolean`; a flag only the code declares is also tested on bronze (`accepted_values [Y, N]`), so no other value turns into NULL unseen |
| a list of codes | a check constraint | `accepted_values`, fails the build |
| a list of codes | the application model (`AD_Ref_List`) | `accepted_values`, **warns**: the dictionary can add values |
| a logical foreign key | the application model, and the database declares none | `relationships`, **warns** |

`flags-as-text = true` keeps flags as text. Tables that keep purged rows get `_ekos_purged_at_source` (when the purge
was detected). A `history` snapshot closes a row deleted at the source (`hard_deletes: invalidate`); its
`dbt_valid_to` is when the delete was seen, not when it happened.

`lakehouse run [--in-process] [--wait]` launches the Dagster job through `dagster-url`; the console's Lakehouse page
has **Run the pipeline**. Use `--in-process` for pipelines of hundreds of tables. Dagster for a project in the EKOS
home needs `EKOS_HOME`, `EKOS_LH_PROJECT_NAME`, the project's source checkout mounted (read-only is enough), and for
Oracle the Instant Client and `libaio.so.1`.

When a fix changes how a column is loaded (an Oracle `CHAR(n)` is now padded back to *n*), `generate` requests a
reload of every incremental table it affects, since an incremental load never rewrites an unchanged row. An Iceberg
table whose source name has a `$` (Oracle's `CREATE$JAVA$LOB$TABLE`) is named without it: Trino reads `t$x` as a
metadata table of `t`.

### Mart requirements (EKOS RFC 0215)

Step 4 turns a request into an approved requirement before any gold is built:

```bash
ekos-lakehouse lakehouse requirements draft --mart sales_by_region --text "monthly sales by product category and region"
ekos-lakehouse lakehouse requirements show --mart sales_by_region          # terms, questions, silver tables
ekos-lakehouse lakehouse requirements edit --mart sales_by_region \
    --term region --value "c_region.name via c_orderline.c_bpartner_location_id, c_location.c_region_id"
ekos-lakehouse lakehouse requirements approve --mart sales_by_region       # commits marts/sales_by_region.md
ekos-lakehouse lakehouse gold draft pipeline/marts/sales_by_region.md
```

`--text` uses the model routed to the `requirements` task (`[llm.tasks.requirements]`; a metered route needs
`--allow-metered`), and `--file` takes a description as written. EKOS resolves every term against the deployed plan,
and the model never answers a question. `… via table.column` chooses among several join paths; a join is at most four
keys long. With `require-plan-approval`, `gold draft` builds only approved requirements. The console's
**Requirements** page does all of it.

### Marts (EKOS RFC 0228)

Step 7 takes each approved requirement to a reconciled gold table:

```bash
ekos-lakehouse lakehouse marts propose --mart sales_by_region     # a branch ekos/gold/<mart>/<id>
ekos-lakehouse lakehouse marts merge --mart sales_by_region       # the approval, recorded in the ledger
ekos-lakehouse lakehouse marts build --mart sales_by_region --wait   # only this mart, through Dagster
ekos-lakehouse lakehouse marts reconcile --mart sales_by_region   # each measure: mart total vs silver
ekos-lakehouse lakehouse marts show --mart sales_by_region
```

Changing a mart (EKOS RFC 0257, 0260): `lakehouse marts edit --mart M --step N` with `--add-measure`,
`--change-measure <name> --definition '…'`, `--add-filter` and the other edits. The preview shows each step's rows and
each measure's total before and after (`revenue: before 324286.35 → after 323863.20 (−423.15)`); on DuckDB gold the
plans and grain gates run in DuckDB. A modifying edit needs `--confirm` and a new approval; an additive one (a new
column) to an approved requirement carries the approval forward, recorded under the editor's name. `lakehouse spec
[--out spec.md]` writes the specification from the project's records.

`lakehouse run --asset <name>` launches one asset, reloading Dagster's code location when the asset was added after it
started. The console's **Marts** page shows the SQL beside the requirement, which terms a model drafted, the tests,
the totals and the lineage. Generated schedules are on by default: on a test machine, decide whether they should run
before starting Dagster.

### Gold marts on DuckDB (EKOS RFC 0259)

Bronze and silver stay on Trino. Gold can be built by dbt-duckdb instead, into one DuckDB file a
BI tool reads without a server:

```toml
[extensions.lakehouse.gold]
engine      = "duckdb"                                  # default "trino"
catalog-url = "http://127.0.0.1:58181/api/catalog"     # Polaris' Iceberg REST endpoint
warehouse   = "lakehouse"
marts-file  = ".lakehouse/marts/marts.duckdb"           # in the pipeline repository, never committed
# Credentials by variable name only (these are the defaults):
s3-key-id-env      = "AWS_ACCESS_KEY_ID"
s3-secret-env      = "AWS_SECRET_ACCESS_KEY"
client-id-env      = "EKOS_LH_POLARIS_CLIENT_ID"
client-secret-env  = "EKOS_LH_POLARIS_CLIENT_SECRET"
dbt    = "dbt"        # with dbt-duckdb 1.11.1
python = "python3"    # with duckdb 1.5.6, reads the marts file read-only for the reconciliation
```

`lakehouse generate` then writes a dbt-duckdb project to `gold-duckdb/`: `profiles.yml` loads
`httpfs` and `iceberg`, creates the S3 and Iceberg secrets from the variables it names, and an
`on-run-start` macro attaches the Polaris catalog as `lh`; silver is a dbt source read from it. A
mart proposal (`gold draft`, `marts propose`) writes its model there, checked in DuckDB's dialect.
Endpoints can be overridden at run time with `EKOS_LH_S3_ENDPOINT`, `EKOS_LH_ICEBERG_URL` and
`EKOS_LH_ICEBERG_WAREHOUSE`.

```bash
ekos-lakehouse lakehouse gold publish   # build into marts.next.duckdb, test, reconcile, publish
```

`gold publish` builds every mart into `marts.next.duckdb`, runs the dbt tests, reconciles each
additive measure's total in the file with the same aggregate over silver in Trino (both rendered in
RFC 0155's canonical form), and only then renames the file over `marts.duckdb`. Any failure leaves
the published file as it was and says which step failed and why. Each mart's run and reconciliation
is recorded like a dbt-trino build's, so the Marts page, health and freshness read DuckDB marts the
same way. In Dagster the marts are the `gold_duckdb` asset group, after silver, in the scheduled job.
The live suite is `EKOS_LH_DUCKDB_LIVE=1 cargo test -p ekos-lakehouse-ext --test gold_duckdb_live`.

### Documentation (EKOS RFC 0230)

Step 2 publishes the project's documentation as one tree (EKOS RFC 0292, `ekos docs generate --layout data-project`):
the source estate EKOS generates from the ledger (RFC 0214) under `source/`, and — once the pipeline repository
exists — lakehouse-docs' pages for the target, lineage, quality, governance and operations, with a `coverage.md`
that lists every standard deliverable as generated, partial, missing or for a person to write. The target pages
include its data models (RFC 0293), the source-to-target mapping, a transformation specification per model, business
rules, requirements and constraints, the pipeline catalog and error handling (RFC 0294; stated requirements go in
`pipeline/docs/requirements.yaml`):

```toml
[extensions.lakehouse.docs]
target = "github"            # github | azure-devops | confluence
repo = "owner/name"          # github: whose wiki; prefix = "…" shares one wiki; sidebar = "keep"
# azure-devops: org-url, project, wiki, root-path · confluence: space, parent-id, title-prefix
# profile = "auto"           # auto | must | should | enterprise (EKOS RFC 0292)
# python = "python3.12"      # runs lakehouse-docs and the publishers
```

```bash
ekos-lakehouse lakehouse docs generate           # pages into <project>/docs/estate (output = …)
ekos-lakehouse lakehouse docs publish --dry-run  # what would change; nothing sent
ekos-lakehouse lakehouse docs publish            # GITHUB_TOKEN / AZDO_PAT / CONFLUENCE_* from the environment
ekos-lakehouse lakehouse docs show
```

lakehouse-docs and its publishers are compiled into the binary. `generate` runs lakehouse-docs on the pipeline
repository into `<state>/lakehouse/docs/staging` (Python 3.11+ with PyYAML and sqlglot: `python` when set, else the
first of `python3`, `python3.13`, `python3.12`, `python3.11` that has them) and composes it with the estate; with no
pipeline yet, or no such interpreter, it says so and the tree covers the source. Pages the earlier estate-only step
left in the directory are removed. The publishers need PyYAML, `requests` for Azure DevOps and Confluence, and
`markdown` for Confluence. Step 2 is done once the latest generation is
published; the console's **Documentation** page has Generate, Preview publish and Publish.

### Run logs and the demo book (EKOS RFC 0218)

Every `lakehouse` command that changes something writes an EKOS run log (`<state>/runs/`, or the console run's
events) with its own stage lines — a requirement resolved or approved, an extraction change, a mart merged, a build
launched, each measure's two totals — and the model calls it made. Step 2 on the bar reads the latest
`--layout data-project` generation (or, before one, the latest `--layout estate` run).

[`tools/demo-book`](tools/demo-book/README.md) walks the console through the seven steps and renders a book from what
it saw: per step the screen, the run log behind it and the numbers, with the narration a person wrote kept in manual
sections. The iDempiere book is in
[ekos-lakehouse-oracle](https://github.com/alexeyban/ekos-lakehouse-oracle/tree/main/book).

## Try it on the sandbox

```bash
docker compose -f deploy/docker-compose.lakehouse.yml up -d      # everything but Dagster
deploy/fixtures/pagila.sh                                         # Pagila, pinned
# in a project directory with the ekos.toml above:
ekos-lakehouse init && ekos-lakehouse lakehouse generate
EKOS_LH_PROJECT=$PWD EKOS_LAKEHOUSE_BIN=$(which ekos-lakehouse) \
  docker compose -f <repo>/deploy/docker-compose.lakehouse.yml --profile orchestrator up -d lh-dagster
# Dagster at http://127.0.0.1:53000 — the bronze job runs on its schedule
```

Or the whole native stack, a sample project and Dagster in one command (about 750 MB of memory at rest):

```bash
curl -fsSL https://raw.githubusercontent.com/alexeyban/ekos-lakehouse/main/install.sh | sh -s -- --engine native
```

## Roadmap

| Milestone | Delivers |
|---|---|
| M0 | the stack in one compose file, Trino SQL in EKOS, cross-engine checksum agreement, load throughput measured |
| M1 | bronze: load mode per table from profile facts, Iceberg DDL and maintenance, reconciliation every run |
| M2 | silver: dbt-trino models generated from source facts, DQ rules as tests, the project compiled back into EKOS |
| M3 | schema changes: classified, safe ones applied, the rest as pull requests with their impact |
| M4 | gold: marts from written descriptions, every term resolved or asked back, anti-invention at 100% |
| M5 | monitoring, alerts, OpenTelemetry, MCP read tools, self-serve docs |
| Phase 4 (0.2.0) | the native profile: `ekos-lake` on DataFusion and iceberg-rust, Lakekeeper and RustFS, silver runner, PostgreSQL endpoint, switch and catalog move, equivalence on five estates, measured |
| Phase 5 (in progress) | `ekos-flow`, an orchestrator whose graph is derived from the pipeline repository (EKOS RFC 0312–0314). Built so far: the state store on SQLite or PostgreSQL, the lease, the event log and the scheduler (`crates/flow-core`, `crates/flow-exec`, `crates/ekos-flow`); the graph read from the repository at any commit, its diff, and `lakehouse graph check` against EKOS's compiled lineage (`crates/flow-graph`). Dagster stays the orchestrator until the conformance run passes |

## Licence

MIT, as EKOS.
