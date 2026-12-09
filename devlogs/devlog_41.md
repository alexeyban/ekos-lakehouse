# Devlog 41 — Semi-structured steps, group_concat, and probes (EKOS RFC 0286, S10)

**Date:** 2026-12-09
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

Kettle Split field to rows, Field splitter, Row normaliser and denormaliser, Data validator and Generate random
value are now relational, and so are Talend `tNormalize`, `tDenormalize` and `tExtractDelimitedFields` and
MySQL's `group_concat`. Each was verified by execution before shipping. For that, the sandboxes gained
**probes**: one step's output rows captured during the run and compared with that step's translation. The probes
and the live MySQL harness found seven errors in the first versions; all are fixed. Pentaho went from 5 611 to
5 950 translated steps on the corpus. Compatibility-mode JavaScript, the largest item in the plan, was not built.

---

## RFC 0286

### What was built

| Component | File |
|---|---|
| `Op::Unnest` (`UnnestSource::Array` / `Rows`), rendered as `CROSS JOIN UNNEST … WITH ORDINALITY` | `etl-rel/src/{model,render}.rs` |
| Functions: `split`, `regexp_split`, `element_at`, `cardinality`, JSON extractors, `random`, `uuid`, array constants, `array_join` | `etl-expr/src/expr.rs` |
| Kettle: Split field to rows, Field splitter, Row normaliser, Row denormaliser, Data validator, Generate random value (`RANDOM_NOTE`) | `kettle-rel/src/steps.rs`, `files.rs` (`text_field`) |
| Talend: `tNormalize`, `tDenormalize`, `tExtractDelimitedFields`, each as its generated Java | `talend-rel/src/lower.rs` |
| MySQL `group_concat` → `array_join(array_agg …)`; MySQL `CONCAT` arguments through `format('%s', …)` | `etl-dbt/src/source_sql.rs` |
| Probe models (`Settings.probes`) | `pentaho-dbt`, `talend-dbt` |
| `pentaho plan-verify --probe FILE:STEP`, `talend plan-verify --probe JOB:COMPONENT`; verify reads the plan's probes; random columns left out | `lakehouse-ext` |
| Kettle runner: probe step added in the staged copy (`add_probe`), loaded into `probes.<name>`; routed step errors are not a failed run (`error_handled`) | `scripts/pentaho-sandbox/run.py` |
| Talend runner: the probed job's delimited file loaded after the job; plans without a database | `scripts/talend-sandbox/run.py` |
| Plans | `scripts/pentaho-sandbox/samples-probes.json`, `scripts/talend-sandbox/packt-probes.json` |
| Live: `group_concat` and numeric `CONCAT` cases | `etl-dbt/tests/source_sql_live.rs` |

### Results

- Kettle samples: 20 probes, **19 equal**, 0 differ, 1 gap (a denormaliser turning a date into text).
- Packt Chapter 5 on Linux (Studio-generated Java, Talend's file library from the Studio): **3 of 3 equal**.
- `group_concat`: 5 forms the same as MySQL 8.4; the case-insensitive ordering differs, as the collation note
  says.
- Scoreboard: Pentaho 5 611 → **5 950** / 9 155 (pg mode 5 436 → 5 712); Talend 2 458 → **2 462**; `dbt parse`
  125 / 125; MARLO-BI +19 enabled gold models. No regression.
- Unchanged: fixture B verify; SICONV and TPC-DI byte-identical; the samples S6 report builds 10 more models
  with the same verdicts.

### Implementation details worth remembering

- **Split semantics differ per engine, and come from their code.** PDI's Split field to rows is
  `Pattern.split(v, -1)`: trailing empty pieces kept, so it is Trino's `split`. Talend's `tNormalize` is
  `String.split(sep)`: the separator is a regex and trailing empty pieces are dropped. That is written as
  stripping trailing separators before `regexp_split`, an empty value gives no row and a null gives one row.
  `tExtractDelimitedFields` is `split(sep, -1)`, with a missing piece as `""`.
- `tDenormalize` appends a null as the text `null` (`StringBuilder.append`).
- The Trino-parse gate's grammar rejects `FILTER (…)` on an aggregate and `CAST(ARRAY[] AS array(varchar))`.
  Write `CASE WHEN count(x) = 0 …` and `slice(ARRAY[CAST(NULL AS varchar)], 1, 0)` instead.
- Kettle probe: the probed step is set to copy (`distribute N`) and gets a new hop. An error hop is not an
  output rows are spread over, because rejected rows go only there. A validator's rejected rows count as its
  errors (`E=`), which no longer marks the run failed.
- A probe takes a step's **last** IR node, its main output.

### Decisions

- **Talend probes read the job's own `tFileOutputDelimited`** rather than adding a component to the `.item`
  and regenerating: less to change, and the three jobs already end in one.
- **JSON input from a field was removed** rather than shipped: no public fixture uses plain paths.
- **Compatibility-mode JavaScript was deferred.** It is a translator of its own. Its fixture is the
  script-values plugin's samples.

---

## Knowledge Captured

- The probes found errors that unit tests based on the documentation had passed:
  - a value field leaves the denormaliser's output even when it is a group field;
  - a validator's type check rejects a value whose type differs;
  - Kettle writes a date with the field's own mask.

  Read the engine's behaviour from a run, not from the step's dialog.
- Trino: an aggregate with `DISTINCT` may be ordered only by its argument (`EXPRESSION_NOT_IN_DISTINCT`), and
  `concat` refuses numbers. MySQL's `CONCAT` prints them as text. `format('%s', x)` prints a double as Java
  does; `CAST` prints it in scientific notation.
- A Studio-generated job that reads delimited files needs `talend_file_enhanced-1.1.jar` (`org.talend.fileprocess`).
  A project the Studio built ships it in `temp/lib`; a generated one takes it from the Studio (`studio_libs`).
- The code generator builds 27 of Packt «Getting started»'s 49 jobs. The rest need the MySQL connector
  5.1.49, which `codegen-libs.json` does not map yet.

---

## Files Changed

| File | Change summary |
|---|---|
| `crates/etl-rel/src/{model,render}.rs` | `Op::Unnest`, empty generator |
| `crates/etl-expr/src/expr.rs` | new functions |
| `crates/kettle-rel/src/{steps,files,build,lib}.rs`, `tests/ir.rs` | Kettle lowerings |
| `crates/talend-rel/src/lower.rs`, `tests/phase2.rs` | Talend lowerings |
| `crates/etl-dbt/src/source_sql.rs`, `tests/source_sql_live.rs` | group_concat, CONCAT |
| `crates/pentaho-dbt/src/lib.rs`, `crates/talend-dbt/src/lib.rs` | probe models |
| `crates/lakehouse-ext/src/{pentaho_verify,pentaho_cmd,talend_plan,talend_cmd,lib}.rs` | `--probe`, verify |
| `scripts/pentaho-sandbox/{run.py,test_run.py,samples-probes.json}` | Kettle probes |
| `scripts/talend-sandbox/{run.py,packt-probes.json}` | Talend probes |
| `tools/corpus-eval/scoreboard.json` | rerun |
| `docs/{pentaho-verify,talend-verify}.md`, `README.md` | probes |
