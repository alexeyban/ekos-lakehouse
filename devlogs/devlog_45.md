# Devlog 45 — Repeated keys in one load of a Kettle dimension (EKOS RFC 0289)

**Date:** 2026-12-10
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

CCAFS's pilot run (devlog_44) left 17 dimension tables that differed. Their cause was one translator defect.
Kettle's Dimension lookup/update reads rows in arrival order and overwrites a type 1 field with each repeat
of its key, so it keeps the last repeat. The dbt snapshot it became versioned every repeat, and the gold
model's join to the stage multiplied them: 146 rows where Kettle wrote 3.

The owner decided the rule:
- **"Last"** means last in the order the transformation states.
- **No stated order:** the result is **order-dependent** and is never called equal.

Reading the cases found two more Kettle behaviours, now matched:
- a null key never matches, so each row with one is a dimension row of its own;
- the unknown member comes only with a first row.

| Run | Before | After |
|---|---|---|
| CCAFS | 22 equal / 18 differ | 23 equal / 15 order-dependent / 2 differ |
| SICONV | 4 equal / 6 differ | 9 equal / 1 order-dependent / 0 differ |

TPC-DI and both Kettle samples runs are unchanged.

**Corpus scoreboard** (`dbt parse` with dbt-trino): no regression. Translated components rise in six Pentaho
projects, both as written and on PostgreSQL. The counts below are as written:
- CCAFS 442 → 474;
- MARLO-BI 1 018 → 1 048;
- breadboard 711 → 721;
- SICONV 46 → 54;
- MOTECH 21 → 23;
- national-voter-file 86 → 87.

---

## RFC 0289

### What was built

| Component | File |
|---|---|
| The order a dimension's rows arrive in: up the main input to a Sort rows step or a source query's `ORDER BY` (plain columns; nulls placed as the engine places them), back down through Filter / Project (renames followed) / Lookup / Window / Distinct / Unnest; a join, aggregate, union or a step in several copies loses it | `crates/pentaho-dbt/src/arrival.rs` (new) |
| Dimension translation: the order fields go to the stage as `ekos_order_<n>`; the snapshot and the gold join read one filter, `row_number() … = 1` per key or any null key; `ekos_key` says per column whether it is null and numbers null-key rows; versions partition by `ekos_key`; the unknown member only `WHERE EXISTS` a stage row; `ModelReport.arrival` | `crates/pentaho-dbt/src/lib.rs` |
| `Outcome::OrderDependent { rows, undecided_keys, order_columns }`, `CompareOptions.undecided`: an undecided key's type 1 tuple is masked on both sides when it is one of the key's candidates | `crates/etl-verify/src/compare.rs` |
| `verify` reads the candidates from the stage table: `rank()` by the stated order (every row when none), keys with more than one tuple, null keys left out | `crates/lakehouse-ext/src/verify_run.rs` |
| The pack: `order_dependent` is «migrated, not proven» with its reason; facts keep `undecided_keys` / `order_columns` | `evidence.rs`, `migration_facts.rs` |
| Republished packs | `docs/demos/ccafs-cgiar/`, `docs/demos/pentaho-samples/` (hashes only) |

### Implementation details worth remembering

- **The filter in the dbt models:**
  ```sql
  SELECT <ekos_key> AS ekos_key, a.* FROM (SELECT x.*, row_number() OVER (PARTITION BY <keys> ORDER BY <last
  first>, <type 1 then type 2 columns>) AS ekos_arrival FROM stage AS x) AS a WHERE ekos_arrival = 1 OR <a key is
  null>
  ```
  The tie-break by values makes every build pick the same row when no order is stated.
- **Undecided keys.** The comparer masks a value only when it is one of the key's candidates. A wrong value
  still shows as a difference.
- **The mutation check** counts a mutant whose output is order-dependent as survived: the data did not catch
  it.
- **Summaries are unchanged when nothing is order-dependent.** "N order-dependent" is added only when N > 0,
  so earlier reports read as before.

### Decisions

- **Masking candidates, not leaving the type 1 columns out.** A left-out column would hide a wrong value. A
  masked candidate hides only what the order does not decide.
- **Every dimension gets the filter, type 2 included.** A repeat with the same type 2 values is one version
  in Kettle too. A repeat whose type 2 values change gets one version here, against one per change in Kettle.
  That stays a difference (CCAFS `dim_tags`) and is a follow-up.

---

## Knowledge Captured

- **Kettle's Dimension lookup/update never matches a null key.** It looks keys up with `=`, so every row with
  a null key inserts a new dimension row, each version 1. Found on `dim_study_types`: two null-key rows, two
  dimension rows.
- **A null-key encoding must keep the other key columns.** The first version encoded every null-key row as
  `n:<arrival>`. On SICONV's two-column key, `(null, 'A1')` and `('A1', null)` then shared a key, and
  `dim_concedente` got versions 2 and 3. Each column now says whether it is null.
- **Kettle adds the unknown member when the first row arrives.** PDI's `checkDimZero` runs in the step's
  first-row block, so an empty load leaves the dimension empty. `dim_milestone_statuses` was the case.
- **Rebuild the binary before regenerating a pack.** `cargo test` and clippy do not rebuild
  `target/debug/ekos-lakehouse`. The first regenerated CCAFS pack came from the old binary and counted 15
  order-dependent jobs as proven (38 of 214). Caught by diffing verdicts against the published pack.
- **`ModelCheck` flattens its outcome.** A field the outcome names like one of the check's own (`columns`) is
  written twice into the JSON. Hence `undecided_keys` and `order_columns`.

---

## Files Changed

| File | Change |
|---|---|
| `crates/pentaho-dbt/src/arrival.rs` | new: arrival order, `ArrivalReport`, tests |
| `crates/pentaho-dbt/src/lib.rs` | dimension filter, null keys, unknown member, `ModelReport.arrival` |
| `crates/pentaho-dbt/tests/translate.rs` | no order, `ORDER BY` through a rename, Sort rows, copies |
| `crates/etl-verify/src/{compare,lib,mutate,report}.rs`, `tests/compare.rs` | `OrderDependent`, `Undecided`, tests |
| `crates/lakehouse-ext/src/{verify_run,pentaho_verify,talend_cmd,evidence,migration_facts}.rs` | candidates from the stage, pack verdict |
| `docs/pentaho-verify.md`, `docs/evidence-pack.md`, `docs/demos/README.md` | the rule, the result, CCAFS numbers |
| `docs/demos/ccafs-cgiar/`, `docs/demos/pentaho-samples/` | regenerated packs |
