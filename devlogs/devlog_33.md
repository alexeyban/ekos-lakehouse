# Devlog 33 — Every corpus package passes `dbt parse` (EKOS RFC 0278, S2: defects D1–D5)

**Date:** 2026-12-07
**PRs:** none (direct to `main`); EKOS devlog_376 (RFC amendments to 0204, 0264, 0268, 0278; D4 in `ekos-talend`)
**Branch:** `main`

---

## Summary

The second slice of the Talend / Pentaho completion plan fixes the five defects S1 measured. **All 125 corpus
packages now pass `dbt parse`** (Talend 99/99, Pentaho 13/13 in each mode; before: 95/99, 8/13, 7/13), and
`known-dbt-parse-failures.txt` is empty. The reader finds job items outside `process/` (EKOS D4), so the harness's
re-layout of the Packt Cookbook is gone and two AODN workspaces read 25 more jobs. `compare` against the S1
scoreboard has no regression.

| Number | S1 (6 Dec) | S2 |
|---|---|---|
| Talend translated / components | 1 971 / 3 407 | **2 048 / 3 520** |
| Pentaho translated / (translated + root causes), PostgreSQL mode | 2 495 / 5 920 | 2 495 / 5 920 |
| Pentaho translated, native | 1 099 / 5 050 | 1 099 / 5 050 |
| `dbt parse` Talend / Pentaho pg / Pentaho | 95/99 · 7/13 · 8/13 | **99/99 · 13/13 · 13/13** |
| Cookbook jobs | 79 (re-laid by the harness) | 79 (from its own layout) |
| panics | 0 | 0 |

---

## What was built

| Defect | Change |
|---|---|
| D1 Pentaho: an enabled model reads a disabled one | `etl-dbt::cascade` (`refs`, `readers_of_disabled`, `reason`), over a package's **files**; `pentaho-dbt::disable_readers` and Talend's loop both use it |
| D2 Talend: two models, one relation (fixture E `STG`/`ODS.DIM_SUPPLIER`, `DIM_MATERIAL`) | a table name written in two schemas keeps the schema in its alias (`stg__dim_supplier`); gate `gates::one_relation_per_model` disables a later duplicate |
| D3 Talend: `- name: null` in `_sources.yml` (AODN: context `url` defaults to the text `null`) | every YAML name double-quoted (`yaml_name`); `talend-rel` makes a file name with no design-time value a gap (`NO_FILE_NAME`), `talend-dbt` asks «which file does … read?» |
| D4 (EKOS) job items outside `process/` | `ekos-talend` pin → `172e8930`; `corpus-eval` drops `relay` |
| D5 Pentaho: `group: gold` names an undefined dbt group | gold YAML writes `meta: {dagster: {group: gold}}`, as silver does |
| «the step has no input» | `kettle-rel::no_input_gap`: «file inputs are not translated yet (RFC 0279)» 1 017, «run-time values are not translated yet (RFC 0285)» 764, «no enabled hop leads into the step» 390 (PostgreSQL mode) |
| `compare` | a package that failed `dbt parse` and passes now: fewer enabled models / translated components go to `other` |

## Where the numbers moved (`compare`)

- **Improvements:** 11 Pentaho and 4 Talend packages parse now; ANFOG_DM jobs 8 → 20, translated 22 → 56;
  ANFOG_RT jobs 8 → 21, translated 19 → 63 (their job items lie outside `process/`).
- **Other (packages that parse now):** the readers D1 disables — breadboard pg silver 368 → 324;
  cgiar-result-dashboard pg gold 57 → 51, silver 76 → 69, native gold 29 → 0 and silver 35 → 0; marlo-bi pg gold
  50 → 48, native gold and silver 3 → 0; motech-bi silver 4 → 3 (pg) and 3 → 2 (native). AODN_CSIRO_CMAR translated
  30 → 29, silver 7 → 6: its `context.url` file input (D3).
- **Golden manifests** (`pentaho-dbt/tests/golden`): samples — the IRs and the report change by the renamed reasons
  only, no model file; AdventureWorks — 7 gold YAMLs (D5), `dim_date`'s IR (reason), and
  `pentaho__adventureworks__fact_sales__dim_sales_territory` now disabled: it reads the disabled
  `gold__dim_sales_territory` (D1; dbt would have refused the project). `bench-gold` unchanged.

## Implementation details worth remembering

- **The cascade works on files, not report rows.** A Pentaho dimension writes a stage model and a snapshot that
  have no report row; a disabled snapshot keeps only its reason comments, so it defines no node, and its reader is
  disabled next round. "Defines a node" = a snapshot file with its `{% snapshot` block, or a model file without
  `enabled=false`.
- **Talend's output is byte-identical on the shared loop** — same rounds, the first disabled `ref()` named.
- **The relation gate first broke a package that parsed.** AODN_AIMS_CTD has two report rows with one model name
  (one file, one dbt node); the gate called them two models on one relation and disabled the node (silver 2 → 1,
  the only regression of the first run). A model never collides with its own name; a unit test holds it.
- **D3 is narrower than first written.** A name with only a run-time hole (`globalMap.get(…)`,
  `System.getenv(…)` + text) still names something a reviewer can map and stays a source; only empty, `null` and
  unset `context.` variables are refused. The broad rule would have cost packages that already parse.

## Decisions

- One shared cascade in `etl-dbt`, not two loops: RFC 0266's direction (engine-neutral pieces move down).
- The schema goes into the alias only for a table name written in more than one schema, decided before any model
  is written: no other package's aliases change.
- `compare`'s exception is narrow: only a fail → pass package, only enabled-model and translated drops.

---

## Knowledge Captured

- **`ANTHROPIC_API_KEY` in the shell makes EKOS's `cli/tests/run_log.rs` call a paid model** at `recover` (the
  test fails on "count 1"): run test suites with `env -u ANTHROPIC_API_KEY -u OPENCODE_API_KEY`.
- dbt's `group:` on a model is a **dbt group** and must be defined; the Dagster asset group is `meta.dagster.group`.
- A Talend context default of the text `null` folds to the file name `null`; unquoted in YAML it is no name at all.

---

## Files Changed

| File | Change summary |
|---|---|
| `crates/etl-dbt/src/cascade.rs` | new: readers of disabled models over a package's files |
| `crates/pentaho-dbt/src/lib.rs` | `disable_readers`, `gold_yml` (Dagster group in `meta`), tests |
| `crates/pentaho-dbt/tests/golden/{samples,adventureworks}.txt` | recaptured (changes listed above) |
| `crates/kettle-rel/src/build.rs`, `tests/ir.rs` | `no_input_gap` and its test |
| `crates/talend-dbt/src/{lib,gates}.rs`, `tests/translate.rs`, `Cargo.toml` | qualified aliases, relation gate, shared cascade, quoted YAML names, file question; tests (`serde_yaml` dev) |
| `crates/talend-rel/src/lower.rs` | file name without a design-time value is a gap (`NO_FILE_NAME`) |
| `Cargo.toml`, `Cargo.lock` | `ekos-talend` → `172e8930` |
| `tools/corpus-eval/*` | `relay` removed, `compare` exception, empty ratchet list, scoreboard, README |
