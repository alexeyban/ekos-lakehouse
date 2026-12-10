# Verify a Talend translation against Talend itself

EKOS checks every translated model before proposing it: Trino must plan it, every component is
labelled, and a model that depends on something untranslated is disabled. What those checks cannot
prove is that the dbt model returns **the same rows** as your job. Only running both on the same
data does that.

`lakehouse talend verify` compares the models with what your jobs wrote. The jobs run in a sandbox
on Linux, in Docker (EKOS RFC 0284); the Windows VM of RFC 0268 stays for a job that needs Windows.

## 1. Build the jobs

A Talend job runs as Java: its classes, the `routines` package and its libraries. See what your
project can be built from:

```bash
ekos-lakehouse lakehouse talend build-inventory <project>
```

| Kind | Where | What the build does |
|---|---|---|
| built jar | `poms/jobs/**/target/<job>_<v>.jar`, or a Studio «Build Job» export | takes it |
| compiled classes | `poms/jobs/**/target/classes` | zips them |
| generated Java | `poms/jobs/**/src/main/java`, or a source root your plan names (`sources`) | compiles it with `javac`, offline |
| not buildable | only `.item` files | see §2 |

`scripts/talend-sandbox/build.py` does this for `run.py`; `--rebuild` compiles from the generated
Java even where a jar ships. Libraries come from the project, the Talend Studio you give
(`EKOS_TALEND_STUDIO`, the plan's `studio_libs`) or `scripts/talend-sandbox/talend-libs.lock`
(fetched once by `fetch-libs.sh`, checked by SHA-256). Nothing is downloaded during a build or a run.

## 2. A project with only `.item` files: the Studio's code generator

Talend Open Studio has no command-line builder, but its code generator runs without the window.
With your Studio install (8.0.1 is what we tested; it is mounted read-only and never published):

```bash
docker/verify/talend-codegen/build.sh <dir>          # optional: codegen.py builds it itself
scripts/talend-sandbox/fetch-libs.sh
EKOS_TALEND_STUDIO=/path/to/TOS python3 -I scripts/talend-sandbox/codegen.py <project-dir> <out>
```

It runs the Studio headless in Docker with no network, logs on to a copy of your project and asks
the Studio to generate every job's Java, as the Studio does when you build a job. `<out>/<project>`
is your project with `poms/` filled; `codegen.json` lists every job, generated or not. The Studio's
library check needs each library a job's components name to be present; the ones it would download
are mapped in `scripts/talend-sandbox/codegen-libs.json`, each with why.

## 3. Run and verify

You need Docker and a throwaway Trino (`docker run -d -p 127.0.0.1:58110:8080 trinodb/trino:483`).

```bash
ekos-lakehouse lakehouse talend plan-verify <project> > plan.json     # then edit it
python3 -I scripts/talend-sandbox/run.py <project-root> plan.json runs/r-1
ekos-lakehouse lakehouse talend verify <project> --run runs/r-1 --trino-url http://127.0.0.1:58110
```

- **The plan** names the jobs in order (`plan-verify` proposes them from the `tRunJob` calls; a job a
  loop calls is one pass of the loop and is kept whole), the jobs each one runs in its own JVM
  (`calls`), the database and its setup SQL, the inputs and where the jobs look for them. Every value
  your project does not state is a sandbox setting, written into the run's manifest with its reason.
  `scripts/talend-sandbox/fixture-b.json` and `ovirt.json` are worked examples.
- **The sandbox:** each job runs in `eclipse-temurin:17-jdk` inside the network namespace of a
  throwaway `postgres:16` on a Docker network with no route out, so its `localhost:5432` is that
  database and nothing else is reachable. The payload is mounted read-only, every capability is
  dropped, memory, process and time limits apply. Everything is removed after the run.
- **Windows paths:** a job that reads `C:/PROJET/in` finds its input: on Linux that path is
  relative, so the runner puts the input at that text under the job's working directory.
- **Database sources** (`gen-inputs --catalog`): `run.py --catalog` sets up the databases and lists
  every relation; `gen-inputs.sh … --catalog <catalog> --create-in <db>` (a call of
  `talend gen-inputs --plan --root`) writes rows for every table the jobs read and do not write, and
  creates in `<db>` each relation no setup script defines, with the columns the jobs' queries read
  and write. The plan's `create_in` names that database when `--create-in` is not given.
- **All of it in one command** (EKOS RFC 0290): with `"data": "generated"` (and `create_in` if some
  relation has no setup script) in the plan `migrate run` wrote, `ekos-lakehouse lakehouse migrate run
  talend <project> --sandbox <ekos-lakehouse>/scripts --trino-url <url>` lists the catalog, writes a
  new root with generated inputs beside the plan (`root-<n>`), runs it and verifies the run. Paths in
  the plan are relative to the observed directory that holds the project.
- **A daemon's pass** (`closing_sleep`): a job whose post-job sleeps until the next period is
  stopped once the JVM's thread dump shows its main thread sleeping in the named component.
- **Your own data:** put your files where the plan's `inputs` say, or load your tables in the setup
  SQL. `gen-inputs` writes rows from the jobs' own logic when you have none (`"data": "generated"`).

`compare_runs.py <run-a> <run-b>` compares two runs table by table (a Linux run with a VM run, or a
compiled build with the shipped jars), paths and the run day in one form.

## Probes: a component's rows (EKOS RFC 0286)

`ekos-lakehouse lakehouse talend plan-verify <project> --probe <job>:<tFileOutputDelimited>` names the
delimited file a job writes. After that job runs, the runner loads the file into `probes.<name>`;
`talend verify` writes a probe model of the rows the component receives and compares the two. Nothing
is added to the job. `scripts/talend-sandbox/packt-probes.json` verifies Packt «Getting started»'s
`tNormalize`, `tDenormalize` and `tExtractDelimitedFields` this way, from Java the Studio's own code
generator wrote (`codegen.py`), with Talend's file library from the Studio (`studio_libs`).

## Without Docker: the Windows VM

`scripts/talend-sandbox/run.sh <project-root> <plan.json> <out>` runs the same payload (`build.py`)
in the libvirt VM of RFC 0268 phase 3, reverted to its clean snapshot before and after. Use it for a
job that needs Windows.
