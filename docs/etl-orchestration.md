# Run-time values and partitions in translated jobs

A Talend job or a Kettle transformation reads some values only when it runs — a context variable
a run can replace, a `${VARIABLE}` in its SQL, the day's folder — and decides how often its parts
run. EKOS RFC 0285 maps those to the lakehouse's own tools instead of refusing them: dbt vars,
Dagster partitions and asset dependencies. Anything else stays a gap with a question; the
translator never becomes a Talend or Kettle runtime.

## What a translation writes

| File | What it is |
|---|---|
| `dbt/macros/ekos_var.sql` | `ekos_var(name, kind, default)`: a run-time value as a **typed SQL literal**. Text is quoted, a number, a date or a boolean is checked against its form, and a value that is not of its kind stops dbt with the variable's name. A value passed at run time can never change the SQL's shape |
| `orchestration/<package>.yml` | every run-time value the models read (`vars`: the dbt var, what the job read, its kind and default, how it is resolved, the models reading it), the `partitions`, run-order `dependencies`, and the components that became plumbing (`mapped`) |
| `dagster/etl.py` | when a package has partitions: the partitioned Dagster assets. `definitions.py` loads it and leaves those models out of its own dbt asset |

A model reads a run-time value as `{{ ekos_var('context__dtDebCalendrier', 'timestamp', '2020-01-01 00:00:00') }}`.
With no value passed it compiles to exactly what the job's default gives; `dbt build --vars
'{"context__dtDebCalendrier": "2021-01-01"}'` gives the run another, as `--context_param` does for Talend.

## What becomes what

| In the job | In the lakehouse |
|---|---|
| Talend `context.x` read by an expression, or as a value in a query (inside quotes, or a bare number) | the dbt var `context__x`, with the context's default |
| Talend `context.x` naming a schema, a table, a host or a folder | folded to its default, as before: a deployment fact |
| Talend `tContextLoad` | no data: its rows are the run's context, passed as those dbt vars (fidelity `orchestrated`) |
| Talend `tFileList` over `context.dir + TalendDate.getDate("YYYYMMDD")` | a **daily** partition: each day lands that day's folder, then builds the models reading it |
| Talend `tFlowToIterate` → `tRunJob` | a **dynamic** partition: one key per iterated row, passed as the child's context parameter |
| Kettle Get variables | the dbt var `kettle__NAME` per field, the variable's static value as default; one row with no input, appended to every row with one |
| Kettle `${VAR}` with no static value in Table input SQL | the dbt var, where it is a value; a variable naming a table or building SQL text stays a gap |
| Kettle System info, no input | one row (the system date is the query's start time) |
| Kettle Block until steps finish, no input | an ordering point with no rows (fidelity `orchestrated`); the steps after it read the tables the waited-for steps write, so dbt's ref order holds |

Not mapped yet: Kettle Get rows from result / Copy rows to result and Set variables between
transformations, a Talend `globalMap.put` computed at run time, a `tFlowToIterate` over a
relational subjob (the join mapping), and file names a Kettle variable builds.

## Running a partition

`ekos-lakehouse lakehouse talend land <project> --folder <dir> [--as <dir>] --trino-url <url>`
lands one folder's files into the `talend_files` tables of the lakehouse's Iceberg catalog, each
parsed as its file component reads it (the code `talend verify` lands with). Only the sources the
folder has files for are replaced. `--as` is the folder as the jobs saw it (each row's `ekos_file`).

The Dagster assets call it with the environment:

| Variable | Meaning |
|---|---|
| `EKOS_ETL_FOLDER__<PARTITION>` | the partition's folder, with the day's pattern: `/data/icommerce/{YYYYMMDD}` |
| `EKOS_ETL_AS__<PARTITION>` | the folder as the jobs read it, when it differs |
| `EKOS_ETL_START_DATE` | the first day of a daily partition (default 2026-01-01) |
| `EKOS_DBT_VARS` | JSON `--vars` for every other dbt build |

`dagster asset materialize -f dagster/definitions.py --select 'group:etl_landing or group:etl' --partition 2026-12-08`
runs one day: the landing asset, then `dbt build --vars '{"<package>__run_day": "2026-12-08"}'` on the
models reading the landed files and everything after them.

`ekos-lakehouse lakehouse talend check-built <project> --run <sandbox run> --legacy-run r1|r2 --trino-url <url>`
compares the tables dbt built with what the project's own jobs left in a sandbox run (`talend
verify`'s comparison, with no build of its own and no mutation check).

## Landed files: `ekos_file`

A landed Talend file has the column `ekos_file`, the file each row came from — the name Pentaho's landed
files use. It was `$path` until RFC 0285: Iceberg reserves `$path` as a hidden column, so a table holding
one cannot be created there, which only running in the real lakehouse showed.
