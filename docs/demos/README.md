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

The packs show no source text (they were written without `--with-source-text`): component and step names, the
SQL EKOS generated, notes, counts and hashes.

## Reproduce

With a throwaway Trino (`docker run -d -p 127.0.0.1:58110:8080 trinodb/trino:483`) and Docker:

```bash
# a workspace whose ekos.toml observes the project
ekos-lakehouse lakehouse migrate run talend tos_project            # compiles, writes the sandbox plan
# the jobs built by the Studio's code generator and rows from gen-inputs: docs/talend-verify.md §2–3;
# the plan used: scripts/talend-sandbox/ovirt.json
python3 -I scripts/talend-sandbox/run.py <built project root> scripts/talend-sandbox/ovirt.json runs/r-1
ekos-lakehouse lakehouse migrate run talend tos_project --run runs/r-1 --trino-url http://127.0.0.1:58110

ekos-lakehouse lakehouse migrate run pentaho pentaho-kettle
python3 -I scripts/pentaho-sandbox/run.py <samples dir> scripts/pentaho-sandbox/samples-probes.json <data dir> runs/p-1   # docs/pentaho-verify.md
ekos-lakehouse lakehouse migrate run pentaho pentaho-kettle --run runs/p-1 --trino-url http://127.0.0.1:58110
```

Each pack's section 9 lists the hashes of every input and output of its run, and the tool versions.

## Why oVirt proves nothing yet

The pack says it job by job. In short:
- four of the sixteen jobs have no model at all;
- the other twelve each write a table that another job also writes, or depend on a step EKOS does not translate
  yet: `tLogCatcher`, or a value only known at run time.

So no table could be compared. That is the honest state of the translator on this project. The questions in
section 5 are what an engineer would answer first.
