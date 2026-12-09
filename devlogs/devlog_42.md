# Devlog 42 — Verification runs in the ledger and the customer evidence pack (EKOS RFC 0287, S11)

**Date:** 2026-12-09
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

`talend verify` and `pentaho verify` now record each run as a `VerificationRun` fact. A run's proof used to live
only in a JSON file in the state directory. The fact holds:
- the hashes of the inputs, the legacy dumps and dbt's compared rows;
- the result per table for both runs;
- the control, the mutation score and the tool versions;
- never a row value.

Talend translations are recorded as Pentaho ones already were. Two human-only commands record an engineer's
answer to a translation's question and a person's sign-off on a job. `lakehouse migration evidence` writes the
customer pack from those facts only, as one HTML page and a JSON file. A job is «proven by execution» only when
the latest run of the current translation compared its tables equal on every run, with the control passed. Four
packs were written, each byte-identical on a second run:

| Pack | Proven by execution |
|---|---|
| oVirt DWH (the plan's exit check) | 0 of 16 jobs |
| Fixture B | 1 of 14 |
| Packt «Getting started» | 3 of 49 |
| Kettle samples | 11 of 127 transformations |

---

## RFC 0287

### What was built

| Component | File |
|---|---|
| `TalendTranslation` facts (per model with its SQL, plus the report and the dbt YAML); `VerificationRun` facts; answers and sign-offs as `LakehouseApproval` records | `lakehouse-ext/src/migration_facts.rs` |
| dbt's compared rows hashed in the harness (`rows_sha256`, `Harness.outputs`) | `lakehouse-ext/src/verify_run.rs` |
| Both verify commands record the translation and the run; `talend translate` records its translation | `talend_cmd.rs` (`record_verification_facts`), `pentaho_verify.rs` |
| Tool versions (this repository's commit, the pinned EKOS revision) | `lakehouse-ext/build.rs` |
| The pack: pure `build` over objects → JSON, `render_html` → one page | `lakehouse-ext/src/evidence.rs` |
| `lakehouse migration answer / sign-off / evidence`; classes review, review, write | `lakehouse-ext/src/migration_cmd.rs`, `lib.rs` |
| `[extensions.lakehouse] evidence-brand` | `settings.rs` |
| Guide | `docs/evidence-pack.md`, README |

### Results

All four packs were written twice and compared with `cmp`: HTML, JSON and manifest are identical.

| Pack | Run | Result |
|---|---|---|
| oVirt DWH | S8 run `ovirt-r11` | 0 of 16 jobs proven; 12 migrated but not proven, each with its reason (two writers of one table, `tLogCatcher`, a disabled input); 4 not migrated. No control (no table compared equal). The pack says so on its first page. |
| Fixture B | `linux-b2`, `--locale fr_FR` | 1 of 14 proven (`jGenerateCalendar`). The two ODS jobs are equal on run 1 and differ on run 2 (the jobs' own refused statements), so they stay unproven. |
| Packt | `packt-r4` (S10 probes) | 3 of 49 proven |
| Kettle samples | `samples-p3` (S10 probes) | 11 of 127 proven, from 19 equal probes |

On fixture B, an answer and a sign-off were recorded and shown. An answer to a question the translation does not
ask is refused.

---

## Knowledge Captured

- **`KirObject.properties` panics when indexed with a key it lacks.** It is a map, not a `serde_json::Value`:
  `o.properties["x"]` panics on a missing key. Use `o.properties.get(k)`; `evidence::prop` returns null instead.
- **Hash a ledger object's properties only in a canonical form.** Serialising `properties` directly gave a
  different SHA-256 on each run, because the map's order is not stable. `evidence::canonical` sorts the keys at
  every level first.
- **The Talend project has two names.** The ledger's Talend objects carry the project's technical label
  (`OVIRT_ENGINE_DWH`). The lakehouse names it after its directory (`tos_project`). The pack finds the label
  through the report's job names (`ledger_label`).
- **The Talend project's name is case-sensitive.** `talend verify` refuses `alimentation_data_warehouse`; use
  `talend scan`'s `ALIMENTATION_DATA_WAREHOUSE`.
- **Fixture B needs `--locale fr_FR`.** Without it `jGenerateCalendar` is disabled (week numbers follow the
  locale), and fixture B shows 2 equal instead of 3.
- **Recording the same run again replaces its fact.** A run's id is engine, project and the manifest's hash. A
  second `verify` of the same run, with other options, appends a newer version under the same id, and readers
  take the newest.
- **A verify with probes makes its own translation.** The probe models change the files, so the hash is new.
  Earlier runs then show as «an earlier translation» and no longer decide the verdict. The pack lists them anyway.
- **A packt workspace's `ekos resolve` stops on one identity conflict.** `--force` was used on this scratch
  workspace.

---

## Files Changed

| File | Change |
|---|---|
| `crates/lakehouse-ext/src/migration_facts.rs` | new: translation, verification, answer and sign-off facts |
| `crates/lakehouse-ext/src/evidence.rs` | new: the pack (build + HTML) and its tests |
| `crates/lakehouse-ext/src/migration_cmd.rs` | new: `lakehouse migration answer / sign-off / evidence` |
| `crates/lakehouse-ext/build.rs` | new: tool versions |
| `crates/lakehouse-ext/src/verify_run.rs` | dbt outputs hashed |
| `crates/lakehouse-ext/src/talend_cmd.rs`, `pentaho_verify.rs` | facts recorded |
| `crates/lakehouse-ext/src/facts.rs` | `pentaho_translation_hash` |
| `crates/lakehouse-ext/src/lib.rs`, `settings.rs` | commands, classes, `evidence-brand` |
| `docs/evidence-pack.md`, `README.md` | guide |
| `Cargo.lock` | EKOS a9afc036 (the two kinds) |
