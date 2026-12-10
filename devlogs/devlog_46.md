# Devlog 46 — Talend `migrate run --sandbox` with generated data (EKOS RFC 0290)

**Date:** 2026-12-10
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

A Talend project with no data of its own now runs end to end from one command. When the sandbox plan
says `"data": "generated"`, `migrate run talend <project> --sandbox <scripts>` does four things:
- sets up the databases and reads their catalog;
- writes a new project root whose input files and tables are generated from the jobs' IR;
- runs the jobs;
- verifies the run and writes the pack.

oVirt DWH went from an empty workspace to its pack in one call, 5½ minutes, with the same verify result as
the hand-made run `ovirt-r11`. The logic that built that root existed only in `gen-inputs.sh` (shell plus
two embedded Python programs); it is now `talend gen-inputs --plan --root`, and the script calls it.

---

## RFC 0290 — generated data for the Talend sandbox

### What was built

| Component | File |
|---|---|
| `talend gen-inputs --plan <plan> --root <root> --out <new root>`: links the root, generates the plan's inputs, rewrites the plan (run 1, `data: generated`, `@plan/` scripts copied, `create.sql` first, `load`); `--create-in` defaults to the plan's `create_in` | `crates/lakehouse-ext/src/talend_cmd.rs` (`gen_root`, `run_one`, `plan_inputs`, `finish_plan`), `lib.rs` |
| `migrate run --sandbox` for Talend with generated data: `run.py --catalog` → `gen-inputs --plan --root` → `run.py` on `root-<n>`; steps recorded as `sandbox-catalog`, `gen-inputs`, `sandbox` | `crates/lakehouse-ext/src/migrate_cmd.rs` (`generated_talend_root`) |
| The runner's root is the observed directory that holds the project, as for `plan-verify` | `migrate_cmd.rs`, `talend_plan.rs` (`base_of`) |
| `plan-verify` proposes `data` and `create_in` (null), each with what it means | `talend_plan.rs` |
| `gen-inputs.sh`: a call of the command, same arguments | `scripts/talend-sandbox/gen-inputs.sh` |
| oVirt's plan states `data: generated`, `create_in: engine` | `scripts/talend-sandbox/ovirt.json` |
| Guide and demo reproduce steps | `docs/talend-verify.md`, `docs/demos/README.md` |

### Results

| Check | Result |
|---|---|
| oVirt, empty workspace, `migrate run … --sandbox` | catalog → root → 4 entries + 8 child jobs → verify → pack; run r-2: 0 equal, 0 differ, 90 not verified; 77 models built, 19 failed; 0 of 16 jobs proven — the same as `ovirt-r11` |
| oVirt root from the command vs the shell script's (`ovirt-root8`) | plan equal; every table file byte-identical |
| Fixture B, `gen-inputs.sh` old (from git) vs new | every file byte-identical; plan equal (keys now sorted) |
| A rerun without `--sandbox` | starts nothing |
| Tests | 586 pass (workspace); clippy and fmt clean; runner unit tests pass |

The translator did not change, so no corpus scoreboard run was needed.

### Decisions

- **One implementation.** The root-building logic moved into Rust and the script calls it. The alternative was
  to call the script from `migrate run`, which would keep two languages for one rule and need the binary on
  `PATH` with the right config.
- **`create_in` is a plan value, never guessed.** The relations oVirt reads from `engine` exist only in
  ovirt-engine. Nothing in the project says which sandbox database should hold them. Without the value, they
  are listed in `generated.json` as not written, as before.

---

## Knowledge Captured

- **The Talend runner's root is not the Talend project directory.** oVirt's plan names
  `packaging/dbscripts/…` and `etl_export/…`, relative to the repository that holds `tos_project`.
  `migrate run` passed the project directory and the first catalog run failed on a missing script. It had
  never been run there: `ovirt-r11` came in through `--run`. The root is now the observed base
  (`talend_plan::base_of`), as `plan-verify` and `build-inventory` already used.
- **`value["key"].as_array_mut()` on a `serde_json::Value` inserts `"key": null` when the key is missing.**
  `IndexMut` creates the entry. Fixture B's plan gained `"databases": null` this way; use
  `get_mut("key")`.
- **oVirt's run needs `EKOS_TALEND_STUDIO`:** the plan's `studio_libs` (dom4j, Jackson,
  commons-collections) come from the Studio install. The runner says so and stops.
- **Generated data does not prove oVirt's jobs.** All 90 tables are "not verified" for translation reasons:
  - tables with two writers;
  - `HistoryDelete`'s run-time date;
  - `tLogCatcher` and `tJDBCSP`;
  - an ambiguous lookup column.
  Those are RFC 0284's follow-ups.

---

## Files Changed

| File | Change |
|---|---|
| `crates/lakehouse-ext/src/talend_cmd.rs` | `--plan/--root` mode, plan rewrite helpers, tests |
| `crates/lakehouse-ext/src/migrate_cmd.rs` | generated Talend root before the runner; runner root = observed base; `--sandbox` hint |
| `crates/lakehouse-ext/src/talend_plan.rs` | `base_of` shared; `data` / `create_in` proposed |
| `crates/lakehouse-ext/src/lib.rs` | `--plan`, `--root` flags |
| `scripts/talend-sandbox/gen-inputs.sh` | a call of the command |
| `scripts/talend-sandbox/ovirt.json` | `data`, `create_in` |
| `docs/talend-verify.md`, `docs/demos/README.md` | one-command run |
| `devlogs/devlog_46.md` | this |
