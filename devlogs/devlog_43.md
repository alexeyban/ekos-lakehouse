# Devlog 43 — `lakehouse migrate run`, the Migration tab, and two public pilot packs (EKOS RFC 0288 Part A, S12)

**Date:** 2026-12-09
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

The migration commands are now one workflow. `lakehouse migrate run <engine> <project>` works through eight
steps: scan, assess, plan sources, translate, draft gaps, review, verify and evidence. Each step's state is derived
from the ledger and the files the steps wrote, so a rerun resumes, and the workflow stops where a person has to
act, naming the command.

`migrate status` shows the same steps in three places: the terminal, a new console «Migration» tab, and two
read-only MCP tools. An open blocking question now stops its job's sign-off.

The oVirt DWH and Kettle samples packs were produced by the workflow and published in `docs/demos/`. CCAFS needs
a MySQL sandbox for Pentaho, the owner's choice, and is Part B.

---

## RFC 0288 Part A

### What was built

| Component | File |
|---|---|
| `migrate status` / `migrate run`: steps derived (`status`, pure over objects + a `Situation`), sub-steps run as child processes of the same binary for the same project (`--home/--tenant/--project` or an absolute `--config`), each step a `LakehouseRun` fact (layer `migrate`) | `lakehouse-ext/src/migrate_cmd.rs` |
| Blocking questions (Talend `append`, `update`, `delete`, `two-writers`): `migration sign-off` refuses while one of the job's is open; the pack marks them and counts them per job | `migration_cmd.rs`, `evidence.rs` |
| MCP tools `ekos_migration_status`, `ekos_migration_evidence` (read-only, allowed under a read scope; the current compile through the config kept when tools are listed) | `lib.rs` |
| Console «Migration» page (`migrate status --json`) | `console.rs` |
| Catalogue classes: `migrate status` read, `migrate run` external | `lib.rs` |
| Public packs | `docs/demos/{ovirt-dwh,pentaho-samples}/`, `docs/demos/README.md` |
| Guide | `docs/evidence-pack.md` (One command), README |

### Results

**oVirt, from an empty workspace:**
1. `migrate run talend tos_project` compiled the ledger, wrote the sandbox plan and stopped: «review it, run the
   sandbox», with the runner's command.
2. `migrate run … --run ovirt-r11` verified that run and wrote the pack: 0 of 16 jobs proven; 126 questions, 125
   of them blocking.
3. A third `run` started nothing.

**Kettle samples:** the workflow with run `samples-p3` gives 11 of 127 proven, and 11 proven jobs waiting for a
sign-off.

**Other checks:**
- the MCP tools answered over `mcp serve`;
- on fixture B, `sign-off jOdsClient` was refused, naming its 5 blocking questions;
- the published packs contain no local path and no secret value; the only matches are column names and
  `${variable}` references.

---

## Knowledge Captured

- **The compiled model is `ckm/model.json.zst`.** It is compressed, so testing for `ckm/model.json` says «not
  compiled» forever. A successful `ekos commit` writes `committed-manifest.json`: test for that.
- **A Talend sandbox plan never says `TODO`.** Its `about` field says what a person sets (database, SQL,
  inputs), so «complete» cannot be inferred. The status says «review it». Pentaho plans do mark `TODO`.
- **Child processes need an absolute config.** `CommandContext::config_path` is as typed, relative to
  `invoked_from`, while children run in the workspace.
- **pentaho-kettle's current licence is BSL 1.1**, not Apache 2.0. Its `LICENSE.TXT` at `a53f75e` says Business
  Source License 1.1. The published pack carries no source text, only names, generated SQL, counts and hashes,
  and the demo README names the licence.
- **oVirt's run was not a plain checkout.** It used the Studio's code generator and rows from `gen-inputs`, so the
  demo's reproduce steps point to `talend-verify.md` rather than a one-liner.

---

## Files Changed

| File | Change |
|---|---|
| `crates/lakehouse-ext/src/migrate_cmd.rs` | new: the workflow |
| `crates/lakehouse-ext/src/migration_cmd.rs`, `evidence.rs` | blocking questions |
| `crates/lakehouse-ext/src/lib.rs`, `console.rs` | commands, classes, MCP tools, Migration page |
| `docs/demos/**`, `docs/evidence-pack.md`, `README.md` | packs and guide |
