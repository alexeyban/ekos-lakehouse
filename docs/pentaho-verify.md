# Verify a Pentaho translation against Pentaho itself

EKOS checks every translated model before proposing it: Trino must plan it, every step is
labelled, and a model that depends on something untranslated is disabled. What those checks
cannot prove is that the dbt model returns **the same rows** as your transformation. Only running
both on the same data does that.

`lakehouse pentaho verify` does it for you (EKOS RFC 0282): your transformations run in a Docker
sandbox, the translated models run on a throwaway Trino, and every table is compared row by row.

## With the sandbox (recommended)

You need Docker, a throwaway Trino (`docker run -d -p 127.0.0.1:58110:8080 trinodb/trino:483`) and
a PDI CE zip (8.x–10.x; the image is built from it and never published):

```bash
docker/verify/build.sh pdi-ce-9.4.0.0-343.zip            # → ekos-pdi:9.4.0.0-343
ekos-lakehouse lakehouse pentaho plan-verify <package> > plan.json   # then fill in every TODO
python3 -I scripts/pentaho-sandbox/run.py --catalog <package-dir> plan.json catalog.json
ekos-lakehouse lakehouse pentaho gen-inputs <package> --plan plan.json --catalog catalog.json --out data
python3 -I scripts/pentaho-sandbox/run.py <package-dir> plan.json data runs/r-1
ekos-lakehouse lakehouse pentaho verify <package> --run runs/r-1 --trino-url http://127.0.0.1:58110
```

- **The plan** says which jobs or transformations run (`entry`), the variables, which connections
  point at the sandbox's PostgreSQL, the setup SQL, the source tables (`sources`) and the inputs.
  Every value your package does not state is a sandbox setting, written into the run's manifest
  with its reason. `scripts/pentaho-sandbox/{siconv,tpcdi,samples}.json` are worked examples.
- **The sandbox:** a Docker network with no route out, the package mounted read-only (its
  connections are rewritten in a staged copy only), every capability dropped, memory and process
  limits, a time limit per entry. Containers and network are removed after the run.
- **Data:** your own files (`"data": "own"`), a sample of yours, or rows generated from the
  transformations' logic (`gen-inputs`: every filter's boundary, both sides of every lookup, the
  known traps such as `''` versus null). `drop_constraints` lets a generated trap reach the output
  instead of rolling a batch back; the constraints it drops are listed.
- **The report** (`<state>/lakehouse/pentaho/<pkg>.verification.json`) gives per gold model
  `equal`, `differs` (with the columns that differ and samples of each side), `order_dependent`
  (below) or `not verified` with the reason; the comparer's control; the mutation score (wrong
  versions of each equal model the data must tell apart); and the steps no row reached (Kettle's
  step metrics).

### A key repeated in one load (EKOS RFC 0289)

Kettle's Dimension lookup/update reads rows in the order they arrive. A type 1 field («Update»,
«Punch through») is overwritten by each repeat of its key, so the dimension keeps the **last**
repeat's values. The translation does the same:
- **One row per key.** It keeps one row per key, the last in the order the transformation states:
  a Sort rows step, or the `ORDER BY` of the source query, carried through steps that keep the
  order. A join, an aggregate, a union or a step run in several copies loses the order.
- **No stated order.** The translation's report (`arrival` on the model) says why, and the model
  picks a row by its values.
- **Null keys.** A key that is null never matches in Kettle (its lookup uses `=`), so each such row
  is a dimension row of its own, here too.
- **Kettle's unknown member** (technical key 0) comes with the first row: an empty load writes none.

`verify` then looks at the stage table: a key is **undecided** when the rows that could be last
disagree on a type 1 column. If the tables are equal once an undecided key's value is accepted as
any of its repeats' values, the result is `order_dependent`, never `equal`. A value no repeat had
is still a difference. A type 2 field that changes between repeats in one load gets one version
here, where Kettle writes one per change: that stays a difference.

## MySQL, and a project with no schema (EKOS RFC 0288)

A connection's `engine` in the plan is `postgres` or `mysql`; `plan-verify` proposes each connection the
package defines with the engine its type runs on. A MySQL connection runs against a throwaway `mysql:8.4`:
- **settings, written into the manifest:** SQL mode `NO_ENGINE_SUBSTITUTION`, table names in lower case,
  utf8mb4;
- **driver:** Connector/J 8.4.0, fetched once from Maven Central, checked by SHA-256 and mounted read-only into
  PDI's `lib`.

A project that ships no schema and no data (CCAFS's `cgiar_result_dashboard`) gets its tables from
`gen-inputs --create`:

```bash
ekos-lakehouse lakehouse pentaho gen-inputs <package> --plan plan.json --out data --create
```

Every table goes into the database of the connection whose steps read or write it, `data/tables/<database>/`,
with a `create.sql` in that engine's dialect. The report's `plan` says the `sql` (`{"data_file": …,
"database": …}`) and `load` entries to add; `migrate run --sandbox` adds them itself. The columns come from:

| Where | What it gives |
|---|---|
| The IR's generator | rows for a single-table source query, both sides of every filter and lookup |
| The SQL text of every other source query (a join, an expression) | the columns it names; a column joined with another table's shares one value domain with it, a column compared with literals takes each literal and one that matches none, an unqualified column of a join goes to the first table |
| The steps | a Table output that lists no fields writes the fields it receives (followed back through Table input, Select values, Database and Dimension lookups); a `SELECT *` source has the columns the steps after it name; a Dimension lookup/update's key, version and validity dates (rows valid from its minimum to its maximum year, version 1) |

A column the queries compare with numbers is created numeric, as Trino does not cast text. `pentaho verify`
then gives the translation the run's catalog, so each source column is read with the type the sandbox database
gave it.

What cannot be created is reported, not invented:
- a stored function of the source database (CCAFS's `is_QA_ready`): its body is not in the repository, so the
  transformations that call it fail in the sandbox, and the pack says why;
- a value a job reads from a file that is not in the repository.

`scripts/pentaho-sandbox/ccafs.json` is the worked example.

## Built by dbt on Iceberg (EKOS RFC 0291)

`verify` builds every model itself in Trino's memory catalog. To check the pipeline repository you
would deploy — dbt building it on Iceberg, through Dagster — use the same sandbox run:

```bash
ekos-lakehouse lakehouse pentaho repo <package> --run runs/r-1 --out repo        # what verify checks
ekos-lakehouse lakehouse pentaho land <package> --run runs/r-1 --trino-url http://127.0.0.1:58080
# Dagster materialises the package's models: dbt build with dbt-trino on Iceberg
ekos-lakehouse lakehouse pentaho check-built <package> --run runs/r-1 --trino-url http://127.0.0.1:58080
```

- **`repo`** writes the translation made with the run's catalog (each source column with the legacy
  database's type, a `SELECT *` source with every column), with the bronze lock, the Dagster
  definitions and the silver dbt project of its sources.
- **`land`** puts the run's source tables under their silver models' names and its files into
  `pentaho_files`, each replaced: the lakehouse then holds what Kettle read.
- **`check-built`** compares each table dbt built with the run's dump, as `verify` does (equal,
  differs, order-dependent); a table dbt did not build is "not verified" with the engine's reason. The
  report is written to `<state>/lakehouse/pentaho/<package>.built.json`.

`scripts/etl-orchestration/ccafs-iceberg.sh <workspace> <package> <run> <work-dir>` runs all four steps
on the lakehouse stack (`deploy/docker-compose.lakehouse.yml`, and the Dagster image built from
`deploy/dagster`). On CCAFS it gives, table by table, the result of `verify`.

## Probes: one step's rows (EKOS RFC 0286)

A step whose rows reach no table — the sample transformations end in a Dummy step — can still be
verified. Name it when you make the plan:

```bash
ekos-lakehouse lakehouse pentaho plan-verify <package> \
  --probe "path/to/t.ktr:Split field to rows" --probe "path/to/t.ktr:Row denormaliser" > plan.json
```

The plan's `probes` list each step with the fields its translation sends on. In **its own copy** of
the transformation the runner adds a Text file output after each probed step, fed by a new hop (the
step is set to copy its rows to every output; one that spreads rows over several outputs, or sends them
to chosen targets, is not probed and the manifest says why). What it writes is loaded into the table
`probes.<name>` and dumped with the run. `pentaho verify` writes a probe model for each step (the IR of
that step, never deployed) and compares it as it compares a target. A column a Generate random value
step fills is left out by name, as a clock column is.

`scripts/pentaho-sandbox/samples-probes.json` probes the Pentaho samples' split, normalise,
denormalise, validate and random-value steps: 19 of 20 compare equal; the 20th is a reported gap.

## By hand

If you cannot run the sandbox, the comparison takes four steps and needs a copy of the source
data, Pentaho Data Integration (PDI, any 8.x/9.x/10.x), and an EKOS Lakehouse project
([install](install.md)).

### 1. Translate

```bash
ekos-lakehouse lakehouse pentaho translate <package> --out /tmp/pentaho-preview
```

Note the transformation you will compare and the gold model it became (`pentaho report
--package <package>` lists both, e.g. `fact_orders.ktr` → `gold__fact_orders`).

### 2. Run the original in PDI

Point the transformation's **output** connection at a scratch schema (never production), and its
input connections at the same source the lakehouse reads:

```bash
# PDI's command-line runner; -param sets named parameters, if the transformation has any
./pan.sh -file=/path/to/fact_orders.ktr -level=Basic
```

PDI writes the result to the scratch table (for example `scratch.fact_orders` in PostgreSQL).

### 3. Build the dbt model

Merge (or check out) the proposal branch in a copy of the pipeline repository and build just the
Pentaho models:

```bash
dbt build --select path:models/silver/pentaho path:models/gold/pentaho
```

### 4. Compare in Trino

Trino sees both: the scratch table through the source catalog, the gold model in Iceberg.
Replace the names and run:

```sql
-- the same number of rows?
SELECT
  (SELECT count(*) FROM shop.scratch.fact_orders)   AS pentaho_rows,
  (SELECT count(*) FROM iceberg.gold.fact_orders)   AS dbt_rows;

-- rows in one and not the other (compare the columns both have)
SELECT 'only in pentaho' AS side, count(*) FROM (
  SELECT order_id, customer_id, CAST(gross AS decimal(18,4)) FROM shop.scratch.fact_orders
  EXCEPT ALL
  SELECT order_id, customer_id, CAST(gross AS decimal(18,4)) FROM iceberg.gold.fact_orders)
UNION ALL
SELECT 'only in dbt', count(*) FROM (
  SELECT order_id, customer_id, CAST(gross AS decimal(18,4)) FROM iceberg.gold.fact_orders
  EXCEPT ALL
  SELECT order_id, customer_id, CAST(gross AS decimal(18,4)) FROM shop.scratch.fact_orders);
```

Two zeros mean the translation reproduced the transformation on that data. Round floating-point
columns to a fixed scale, as above: Java doubles and Trino doubles can differ in the last digit.
Technical keys of slowly changing dimensions are expected to differ (EKOS uses dbt's
`dbt_scd_id`, PDI an integer sequence): leave them out of the comparison.

## Tell us

Open an issue with the **Pentaho verification** template. Send counts, step types and the
fidelity labels from `pentaho report` — **never row values**. A difference is the most useful
result there is: say which step you think caused it. The labels tell you where to look first:
a *rewritten* step names the rule it applied.
