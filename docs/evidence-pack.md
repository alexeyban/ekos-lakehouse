# The migration evidence pack

`lakehouse migration evidence` writes, for one Talend project or Pentaho package, a pack that shows a
customer job by job what the migration did and what was proven by running it (EKOS RFC 0287). An
architect, a data owner and an auditor can each read it without EKOS installed.

```
ekos-lakehouse lakehouse migration evidence talend <PROJECT> --out evidence/
ekos-lakehouse lakehouse migration evidence pentaho <PACKAGE> --out evidence/ [--dbt-results target/run_results.json]
```

It writes three files:

| File | What |
|---|---|
| `evidence.html` | One page, no script and no external file, with print styles: a browser's «Print to PDF» makes the PDF |
| `evidence.json` | The same content for machines |
| `manifest.json` | The SHA-256 of both, the translation and the hash of the ledger facts read |

The pack is written **from ledger facts only**, and the same ledger writes the same bytes: run it twice and
compare.

## Where the facts come from

| Fact | Written by |
|---|---|
| `TalendTranslation` / `PentahoTranslation` | `talend translate`, `pentaho translate`, and both `verify` commands (they translate first) |
| `VerificationRun` | `talend verify`, `pentaho verify`, at their end |
| Answers and sign-offs (`LakehouseApproval`) | `migration answer`, `migration sign-off` |
| Talend jobs, components, column lineage, findings | the EKOS pipeline (`ekos build` … `ekos commit`) |

A `VerificationRun` holds counts, hashes, column names and reasons — never a row value. It contains:
- the hash of each input and legacy output file;
- the row count and the hash of each model's compared rows;
- the result per table, for run 1 and run 2;
- the excluded columns and tolerances;
- the control and the mutation score;
- the tool versions.

The sample rows of a difference stay in the report file in the state directory.

## The verdict

A job is **proven by execution** only when all of these hold:
- the latest verification run of the current translation compared its tables equal with the legacy job's own
  output;
- on every run (first load and incremental);
- with the planted-difference control passed.

A probe (`plan-verify --probe`) counts as a compared table. An `order_dependent` table (EKOS RFC 0289: equal
except for keys repeated in one load with no stated order, see [pentaho-verify.md](pentaho-verify.md)) is not
equal: its job is «migrated, not proven», and the pack says which keys and columns. Anything else is
«migrated, not proven», with the reason. A job with no enabled model is «not migrated», with its gaps. The first page gives the share of jobs
proven.

## Answers and sign-off

```
ekos-lakehouse lakehouse migration answer talend <PROJECT> <JOB>:<COMPONENT> --text "…" [--kind <kind>] [--as <you>]
ekos-lakehouse lakehouse migration sign-off talend <PROJECT> <JOB> --role "data owner" [--as <you>]
```

Both are a person's decisions: catalogue class `review`, so the console signs them as the person signed in, and
no MCP tool reaches them.
- **Answer:** names a question the current translation asks; the pack shows it answered, with who and when.
- **Sign-off:** binds the current translation and its verification runs. When either changes, the pack shows
  it as **stale**, never as signed.

## Sections

1. Verdict: one line per job.
2. Scope and inventory: what EKOS read, components by type, third-party components left to a person.
3. Lineage: models and targets per job, files read, Talend column lineage.
4. Mapping: every component or step, its fidelity, notes, gap and SQL. A step's own configuration only with
   `--with-source-text`.
5. Questions and answers.
6. Proof by execution: every run, per table, with the control, mutation score and paths not exercised.
7. Ongoing guarantees: the dbt tests shipped with the models; their last results with `--dbt-results`.
8. Findings in the legacy jobs (EKOS RFC 0265).
9. Reproduce: versions, hashes, the commands.
10. Sign-off.

The name on the pack is `[extensions.lakehouse] evidence-brand` (default `EKOS`).

## One command: `lakehouse migrate run` (EKOS RFC 0288)

```
ekos-lakehouse lakehouse migrate run talend <PROJECT> [--run <sandbox run> | --sandbox <scripts dir> [--data <dir>]] [--trino-url <url>] [--locale fr_FR]
ekos-lakehouse lakehouse migrate status [talend|pentaho] [<PROJECT>] [--json]
```

| # | Step | What `run` does | When it waits for a person |
|---|---|---|---|
| 1 | scan | compiles the ledger (`ekos build` … `commit`) once | the project is not under the sources; a pipeline stage fails |
| 2 | assess | reads the findings | — |
| 3 | plan sources | — | a connection is not bound to a lakehouse source |
| 4 | translate | `translate` when a lakehouse plan is deployed; otherwise verify translates against the sandbox's plan | no deployed plan and no run yet |
| 5 | draft gaps | nothing unless asked (`translate --allow-metered`) | — |
| 6 | review | lists open questions; a **blocking** one (Talend `append`, `update`, `delete`, `two-writers`) stops its job's sign-off | — |
| 7 | verify | writes the sandbox plan; with `--run`, verifies that run | the plan has values to fill in, or the sandbox has not run |
| 8 | evidence | writes the pack into `<state>/lakehouse/migrate/<project>/evidence` | proven jobs wait for a sign-off |

- **No state of its own:** every step's state comes from the ledger and the files the steps wrote, so a rerun
  starts at the first step not done.
- **History:** each step `run` takes is recorded as a `LakehouseRun` fact (layer `migrate`).
- **Starting the sandbox:** with `--sandbox <ekos-lakehouse>/scripts` (and Docker, `--trino-url`), `run`
  starts the runner itself once the plan has nothing left to fill in.
  - A Pentaho plan with generated data and no setup SQL runs `gen-inputs --create` first, and its `sql` and
    `load` entries are written into the plan.
  - Otherwise `--data <dir>` (Pentaho), or the plan's inputs (Talend).
  - Without `--sandbox`, it prints the runner's command.
