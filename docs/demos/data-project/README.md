# Demo: documenting an EKOS Lakehouse data project with EKOS

An EKOS Lakehouse project is a data project. It reads a source database, generates a pipeline
(bronze SQL, a dbt project for silver and gold, Dagster) and runs it into Iceberg. This demo
builds one on [Pagila](https://github.com/devrimgunduz/pagila), PostgreSQL's DVD-rental sample
database. It runs the pipeline twice, then documents the whole project with one command:

```bash
ekos-lakehouse lakehouse docs generate
```

That command produced everything in [`docs/`](docs/index.md): 263 pages to the standard
data-project deliverables (EKOS RFC 0292–0297), a guide for people on top of them (EKOS RFC 0298),
plus a machine-readable twin in [`docs/_model/`](docs/_model/). No language model was called. Every figure in this README comes
from the run recorded in [`transcript/`](transcript/), on 2026-12-12, on one laptop.

**Start reading here:** [the guide](docs/guide/index.md) · [the rental entity](docs/guide/entities/rental.md) ·
[the home page](docs/index.md) · [what was generated](docs/coverage.md) ·
[source ER diagram](docs/source/er-diagram.md) · [a transformation spec](docs/target/transformations/TR-002-gold__revenue_by_customer_month.md) ·
[source-to-target mapping](docs/lineage/source-to-target-mapping.md) ·
[data-quality rules](docs/quality/data-quality-rules.md) · [containers (C4)](docs/architecture/containers.md) ·
[runbook](docs/operations/runbooks/bronze.md) · [PII and security](docs/governance/pii-and-security.md)

## The result

| | |
|---|---|
| Must-have deliverables | **21 of 21 generated** (the guide is the 21st). All 51 deliverables the default level asks for are generated; 9 more belong to higher levels or to sources this project lacks ([coverage](docs/coverage.md)) |
| Pages | 263 Markdown pages (22 of them the guide), 1,908 links, 0 broken; 87 diagrams on 48 pages, all of which render |
| Source estate | 71 tables, 8 views, 9 routines, 16 triggers, 37 foreign keys, from the live catalog; each count equals the database's own |
| Target | 16 bronze and 16 silver tables, 2 gold marts; 18 transformation specs (`TR-nnn`) from the SQL itself |
| Quality and governance | 142 data-quality rules (`DQ-nnn`), 11 business rules, 196 source-to-target mapping rows, 8 decision records, 17 PII candidates |
| Measured | load and build: median 58.8 s over 2 runs; 137 of 137 dbt checks passed; 16 of 16 tables reconciled with the source; lineage 110/110 columns; lint 23/23 files |
| Twin (`_model/`) | 147 files, `ranking.json` among them: one YAML per dataset (71 source, 16 bronze, 16 silver, 2 gold), `stm.csv`, the rule registers, ids, coverage, a hash manifest and 34 OpenLineage files, all valid against the published OpenLineage schemas |
| Time | 1.1 s to generate everything into an empty folder; a second run writes nothing |

<table><tr>
<td><img src="images/system-context.png" alt="C4 system context" width="300"></td>
<td><img src="images/containers.png" alt="C4 containers from the declared compose file" width="300"></td>
<td><img src="images/er-diagram.png" alt="Source ER diagram" width="420"></td>
</tr><tr><td>System context</td><td>Containers, from the declared compose file</td><td>Source ER diagram</td></tr></table>

(GitHub draws every diagram in the pages itself; these three are pictures of them.)

## Readable by people (EKOS RFC 0298)

The pages above are complete; RFC 0298 makes them readable. [`guide/`](docs/guide/index.md)
starts from who is reading — analyst, engineer, data steward, architect — and what they came to
do. It describes the 16 core entities ([why these](docs/source/scope.md)): what one row is, the
fields that matter, relationships in sentences, where each goes in the lakehouse and what to
watch out for. It also has the [document flow](docs/guide/processes/document-flow-1.md) EKOS
found from the references between the tables that record events (rental → payment), the
[questions the marts answer](docs/guide/questions.md) and [what needs a person](docs/guide/attention.md).
The reference follows the same rules: one page per source table, repeated items said once with
the count, empty columns and unfilled sections out of sight.

`lakehouse docs check --readability` checks fifteen rules (a lead sentence, labelled codes, one
page per subject, patterns, no blanks, size budgets, small diagrams, …) and `--reader-eval` asks
the five questions in [`project/reader-eval.yaml`](project/reader-eval.yaml), each passing when
the named page answers it within 40 lines ([22](transcript/22-readability.txt)):

| | before | after |
|---|---|---|
| Readability warnings | 566 | 58 |
| Reader questions answered | 0 of 5 | 5 of 5 |

## How it works

```mermaid
flowchart LR
  DB[(Pagila<br/>PostgreSQL 18)] -->|live catalog, read-only| L[EKOS ledger]
  P[pipeline repo<br/>bronze SQL · dbt · Dagster · marts] -->|compiled| L
  P --> LD[lakehouse-docs]
  E[run evidence<br/>runs · health · reconcile · checks] --> LD
  H[lakehouse-docs.toml<br/>what only people know] --> LD
  L -->|estate: source models, dictionary, logic, findings| C[EKOS composer]
  LD -->|target, lineage, quality, governance, architecture, operations| C
  C --> D[docs/ — one tree, front matter, coverage]
  C --> T[_model/ — the twin]
  D --> K{docs check}
  T --> K
  L --> K
  DB -.->|--live| K
```

1. **The source side comes from the ledger.** EKOS reads the database catalog through a role
   that cannot write. It compiles tables, keys, views, routines and triggers into its ledger, and
   writes the source models, data dictionary, logic and findings from that ledger.
2. **The target side comes from the pipeline repository.** lakehouse-docs reads what
   `lakehouse generate` wrote: the deployed plan, the dbt models and the mart descriptions. It
   also reads the evidence of real runs. From these it writes the transformation specs, mapping,
   lineage, quality rules, architecture and runbooks.
3. **The composer makes one tree.** Each page is placed by the data-project profile and gets
   front matter (id, owner, status, the ledger commit it describes). Every link is rewritten to
   its page's new place, and `coverage.md` says what exists.
4. **The twin is the same content for machines.** Where it goes is a choice the project must
   make once (`repo`, `wiki`, `both` or `none`). This demo keeps it in the repository.
5. **`docs check` says whether the docs are still true.** It runs after every generation and on
   demand. It checks:
   - tables that changed in the ledger since the docs were generated;
   - files in the twin edited by hand;
   - hand-written notes that name a column that does not exist;
   - with `--live`, the source database against the documented model, without recompiling.

## The walkthrough

Every command below was run as shown; the full output of each step is in [`transcript/`](transcript/).

**1. The stack and the source.** These are the lakehouse compose stack (Trino 483, Polaris,
SeaweedFS, PostgreSQL 18) and Pagila, pinned to a commit and checked by SHA-256. The source role
only reads, and `doctor` proves it
([01](transcript/01-doctor.txt)):

```
ok    columns  pagila via catalog pagila  the connector exposes all 94 columns of 16 tables
ok    role     pagila_reader  the source refuses this role's writes
```

**2. Plan and generate the pipeline** ([02](transcript/02-plan.txt), [03](transcript/03-generate.txt)).
EKOS chooses each table's load mode from the evidence. `rental` and `customer` load
incrementally because a watermark is declared, and each has a trigger that moves it on every
update. EKOS also lists PII candidates, which it does not mask until a person lists them:

```
public.rental   → bronze_public.rental   incremental by last_update + deletes  8 cols
16 tables planned, 0 refused
PII candidates, not masked until listed in [extensions.lakehouse.pii] (17):
```

**3. Gold marts from written descriptions.** The first draft asked for rentals and revenue in one
mart. EKOS wrote no SQL and asked a question instead ([04](transcript/04-gold-draft-questions.md)):

> `payment` cannot be joined to `rental` along at most 4 foreign keys from `rental` towards it;
> joining the other way would repeat rows of `rental`

Split into [two marts](pipeline/marts/), the revenue one asked again
([05](transcript/05-revenue-questions.md)). Pagila's partitioned `payment` declares its foreign
keys only on its partitions. With `payment.customer_id` as the customer, both resolved
([08](transcript/08-gold-draft-revenue_by_customer_month.txt)):

```
proposed gold mart revenue_by_customer_month on ekos/gold/revenue_by_customer_month/03e8b82c074c (9 atoms checked, nothing invented)
```

**4. Run it.** One Dagster run loaded bronze and built silver (130 of 130 checks). The mart
branches were merged, which is the review, and a second run built gold and reconciled each
measure with silver: 137 of 137 checks passed, 34 tables healthy
([06](transcript/06-run.txt), [09](transcript/09-run2.txt), [status](transcript/09-status.txt)).

**5. Compile the ledger** ([10](transcript/10-compile.txt)). The project's `[[databases]]`
entry reads the live catalog. Census and compiled counts are equal for every kind.

**6. Collect run evidence** ([11](transcript/11-collect.txt)). This gathers runs, health,
reconciliation and `lakehouse check`: lineage, test coverage, drift and lint.

**7. Generate the documentation.** It refuses to run until the project chooses where the twin
goes ([12](transcript/12-docs-no-choice.txt)), then makes the choice
([13](transcript/13-docs-twin.txt)) and generates ([14](transcript/14-docs-generate.txt)):

```
$ ekos-lakehouse lakehouse docs twin --repo
$ ekos-lakehouse lakehouse docs generate
data-project docs: 243 file(s) — 243 written, 0 unchanged, 0 removed → ~/pagila-lakehouse/docs/estate
  Must: 20 of 20 generated
  twin: 146 file(s) in _model/ — 146 written, 0 removed ([docs.twin] publish = "repo")
docs check: … ok: no finding
```

A second run writes nothing ([15](transcript/15-docs-rerun.txt)).

**8. Is it still true? `docs check`**, four ways to break it:

| What changed | What `docs check` says | |
|---|---|---|
| A file in the twin edited by hand | `twin  _model/datasets/silver.public__film.yaml: edited by hand: its hash is not the one in the manifest` | [16](transcript/16-check-twin-edit.txt) |
| A hand-written note names a column that does not exist | ``manual  source/data-model/other/film.md#table.film.notes: names `film.price`, but film has no column price`` | [17](transcript/17-check-manual.txt) |
| A column added in the source, not yet compiled | `live  public.film.streaming_url: new nullable column: the source differs from the documented physical model` | [18](transcript/18-check-live.txt) |
| The same change, compiled into the ledger | `ledger  source/data-model/other/film.md: its table changed since the docs were generated` (only that page) | [19](transcript/19-check-ledger.txt) |

Each exits 1. Regenerating puts the column on the page ([20](transcript/20-regenerated.txt)).
Dropping it again, recompiling and regenerating takes it off, and every check is clean again
([21](transcript/21-final-check.txt)).

## What people write, and what is left for them

EKOS writes nothing it cannot cite. What only people know comes from
[`project/lakehouse-docs.toml`](project/lakehouse-docs.toml): the purpose, scope, source
description, a short glossary, and which compose file is the deployment. Anything not stated
there becomes a marked section on its page, kept on every regeneration. The demo fills two of
them by hand, the way a person would: the home page's purpose and a note on
[`film`](docs/source/data-model/other/film.md#notes). Both survived every regeneration above.
Still open, shown on the pages as sections to fill:
- owners and stewards;
- SLAs and freshness targets;
- consumers;
- alert recipients.

What the documentation says about this project, as found:
- **17 PII candidates are not masked**, `staff.password` among them
  ([PII and security](docs/governance/pii-and-security.md)). A project lists them in
  `[extensions.lakehouse.pii]`; this demo left them as found.
- **No silver model has a description** (0 of 110 columns): `lakehouse check`'s documentation
  figure, shown in [code quality](docs/quality/code-quality.md).
- **Run times are from two runs.** More scheduled runs make the runbook's median and p95
  meaningful.

## Reproduce

```bash
cargo build --release                      # this repository
docs/demos/data-project/run.sh ~/pagila-lakehouse
```

[`run.sh`](run.sh) does every step above, from no stack to the documentation, in about 4.5
minutes. It needs Docker and a Python 3.11+ with PyYAML and sqlglot (sqlfluff too, for the lint
figure), and leaves the stack running as compose project `ekos-dpdemo`. The drift checks of step
8 are run by hand, as shown in their transcripts.

## What is here

| Path | What |
|---|---|
| [`docs/`](docs/index.md) | the generated documentation, as `lakehouse docs generate` wrote it (with the two hand-written notes) |
| [`docs/_model/`](docs/_model/) | the twin: datasets, mapping, registers, OpenLineage, manifest |
| [`pipeline/`](pipeline/) | the pipeline repository the docs describe (bronze SQL, dbt, Dagster, marts, proposals, collected evidence; without its git history and dbt's build output) |
| [`project/`](project/) | `ekos.toml`, `lakehouse-docs.toml` and the reader eval (`reader-eval.yaml`) |
| [`transcript/`](transcript/) | the output of every step |
| [`run.sh`](run.sh) | the whole demo, from nothing |

## Fixed while building it

Building this demo found seven bugs, each fixed with a test before the pack was generated:

| Where | Bug | Fix |
|---|---|---|
| EKOS | The live PostgreSQL catalog failed on PostgreSQL 18 (`unknown pg_constraint.contype "n"`: PG 18 records NOT NULL in `pg_constraint`) | EKOS `1599591e` |
| EKOS | A database returning to an earlier state (a column added, then dropped) kept the in-between state in the compiled model: content-addressed artifacts keep their first timestamp | EKOS `964c204a` |
| EKOS + lakehouse | The source estate listed the pipeline's own bronze tables (13 pages), compiled from its SQL | `[docs-estate] exclude`, EKOS `3b24edb8`; the lakehouse excludes its target catalog by default, ekos-lakehouse `7a75839` |
| EKOS | The source logic was nearly all pgvector's internal functions (114 of 123 routines): a PostgreSQL catalog read an extension's members as the application's | EKOS `6f2bc122` |
| lakehouse-docs | A deployment file outside the pipeline repository was labelled with the generating machine's directory names | ekos-lakehouse `b544d3e` |
| lakehouse | `lakehouse proposals` listed merged branches as waiting for a merge | `--no-merged`, ekos-lakehouse `7a75839` |
| lakehouse | `docs check --live` printed a Rust enum name (`NewNullableColumn`) | plain words, ekos-lakehouse `7a75839` |

Pagila is © Devrim Gündüz and contributors, under the PostgreSQL License; the generated
documentation derives from its schema.
