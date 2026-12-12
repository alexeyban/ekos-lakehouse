# Demos

**[data-project](data-project/README.md)**: a data project documented by EKOS. Pagila is loaded
into Iceberg (bronze, silver, two gold marts, two measured runs). Then
`lakehouse docs generate` writes 240 pages to the standard deliverables, all 20 Must, plus a
machine-readable twin. `docs check` catches each kind of drift. Rebuilt from nothing by its
`run.sh`.

# Migration evidence packs: public pilots

Each directory is the evidence pack `lakehouse migrate run` wrote for one public project (EKOS RFC 0288): a
customer would receive the same. Open `evidence.html` in a browser; `evidence.json` is the same content for
machines and `manifest.json` holds the SHA-256 of both. A pack says «proven by execution» for a job only when
the latest verification run compared all its tables equal with the legacy job's own output, on every run, with
the planted-difference control passed — see [the evidence pack guide](../evidence-pack.md).

| Pack | Project | Licence | Proven by execution |
|---|---|---|---|
| [ovirt-dwh](ovirt-dwh/evidence.html) | [oVirt DWH](https://github.com/oVirt/ovirt-dwh) at `8c1478f`, Talend on PostgreSQL | Apache 2.0 | 0 of 16 jobs, each with why |
| [pentaho-samples](pentaho-samples/evidence.html) | Kettle's samples in [pentaho-kettle](https://github.com/pentaho/pentaho-kettle) at `a53f75e`, Pentaho on files | Business Source License 1.1 | 11 of 127 transformations, through probes |
| [ccafs-cgiar](ccafs-cgiar/evidence.html) | [CCAFS cgiar_result_dashboard](https://github.com/CCAFS/cgiar_result_dashboard) at `b723aae`, Pentaho on MySQL, 214 transformations | GPL 3 | 23 of 214 transformations |

The packs show no source text (they were written without `--with-source-text`): component and step names, the
SQL EKOS generated, notes, counts and hashes.

## Reproduce

With a throwaway Trino (`docker run -d -p 127.0.0.1:58110:8080 trinodb/trino:483`) and Docker:

```bash
# a workspace whose ekos.toml observes the project
# oVirt: no engine data in the repository; the workflow generates it and starts the sandbox (EKOS RFC 0290)
ekos-lakehouse lakehouse migrate run talend tos_project            # compiles, writes the sandbox plan
cp scripts/talend-sandbox/ovirt.json <state>/lakehouse/migrate/tos_project/plan.json   # the plan used,
cp scripts/talend-sandbox/ovirt-*.sql <state>/lakehouse/migrate/tos_project/           # with its seeds
EKOS_TALEND_STUDIO=<Talend Open Studio 8.0.1> \
ekos-lakehouse lakehouse migrate run talend tos_project --sandbox scripts --trino-url http://127.0.0.1:58110

ekos-lakehouse lakehouse migrate run pentaho pentaho-kettle
python3 -I scripts/pentaho-sandbox/run.py <samples dir> scripts/pentaho-sandbox/samples-probes.json <data dir> runs/p-1   # docs/pentaho-verify.md
ekos-lakehouse lakehouse migrate run pentaho pentaho-kettle --run runs/p-1 --trino-url http://127.0.0.1:58110

# CCAFS: no schema and no data in the repository; the workflow generates both and starts the sandbox
ekos-lakehouse lakehouse migrate run pentaho cgiar                  # writes the plan; fill it as scripts/pentaho-sandbox/ccafs.json
ekos-lakehouse lakehouse migrate run pentaho cgiar --sandbox scripts --trino-url http://127.0.0.1:58110
```

Each pack's section 9 lists the hashes of every input and output of its run, and the tool versions.

## Why oVirt proves nothing yet

The pack says it job by job. In short:
- four of the sixteen jobs have no model at all;
- the other twelve each write a table that another job also writes, or depend on a step EKOS does not translate
  yet: `tLogCatcher`, or a value only known at run time.

So no table could be compared. That is the honest state of the translator on this project. The questions in
section 5 are what an engineer would answer first.

## What CCAFS shows

CCAFS ships its ETL and nothing else: no schema, no data, no configuration. EKOS read the tables from the
transformations themselves (`gen-inputs --create`, see [pentaho-verify.md](../pentaho-verify.md)), generated
rows for them, and ran all 194 transformations of the eleven cubes in a sandbox MySQL.
- **Ran:** 129 transformations ran to their end.
- **Failed in the sandbox, 65:**
  - most call a stored function of MARLO's own database (`is_QA_ready`, `is_policy_excluded`,
    `clean_html_tags`, …), whose body is not in the repository;
  - the rest read what those did not write.
- **Compared:** 23 tables are equal to the legacy run, 15 are order-dependent, and 2 differ.
- **Order-dependent (EKOS RFC 0289):** a Kettle dimension whose fields are «Update» keeps one row per key, the
  last repeat's, in the order rows arrive. These transformations read `select * from stg_…`, which states no
  order, and the generated data repeats keys with different values. So which value Kettle kept is not
  decided by the transformation. Each such table is equal everywhere else, and its repeated keys hold one of
  the values a repeat had. The pack never counts it as proven.
- **The 2 differences:**
  - `dim_tags` is a type 2 dimension that gets several versions of one key in one load. A dbt snapshot sees
    one state per build.
  - `stg_trainees_2018_fact` is not yet explained.
- **Found by this run, now fixed:** the first translation versioned every repeat of a key (146 rows where
  Kettle wrote 3), gave a row with a null key no values, and added Kettle's unknown member to an empty load.
