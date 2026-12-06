# Devlog 32 — The translator corpus harness: scoreboard, dbt parse gate, compare (EKOS RFC 0278, S1)

**Date:** 2026-12-06
**PRs:** none (direct to `main`); EKOS devlog_375
**Branch:** `main`

---

## Summary

First slice of the Talend / Pentaho completion plan (EKOS `docs/plans/talend-pentaho-completion-plan.md`,
umbrella RFC 0278). The one-off harness of 6 Dec (two examples both named `corpus`, three Python scripts, a shell
loop) became `tools/corpus-eval`, a workspace member. It reads the 29 projects pinned in `corpus.toml`, translates
them as the lakehouse does, runs `dbt parse` on the project a real run deploys, and writes `scoreboard.json`
(counts only). `compare` fails when any project gets worse. No translator changed: this slice only measures.

Reproduced from a clean fetch: **Talend 1 971 / 3 407** translated; **Pentaho (PostgreSQL mode) 2 495 / 5 920**;
Talend `dbt parse` failures the same four packages. Pentaho `dbt parse` is **7 / 13**, not 9 / 13: the harness's
stub `_groups.yml` hid a fifth defect (below).

---

## What was built

| Part | What |
|---|---|
| `tools/corpus-eval/corpus.toml` | 29 projects (12 Talend + 13 Pentaho corpus, Talend fixtures B–E): full 40-hex commits, licence found at the commit (`none` for 13), `path` (only `assemblies/samples` of `pentaho-kettle`), `relay` (the Cookbook, until D4) |
| `scripts/corpus-fetch.sh <dir>` | shallow fetch of each commit into `<dir>/<engine>/<name>`, prints the licence files found |
| `corpus-eval scoreboard` | every entry → read → synthetic plan → translate → `dbt parse` → `scoreboard.json`; `--out` writes each package as the repository a run deploys; `--only`, `--no-dbt` |
| `corpus-eval talend|pentaho <dir>` | one directory outside the list |
| `corpus-eval rootcause|dbt-parse <out>` | root causes / `dbt parse` over written packages |
| `corpus-eval compare old new` | exit 1 on a missing project, a new panic, fewer jobs/components/translated/enabled models, a lost `dbt parse` |
| `tests/dbt_parse.rs` | bench-gold always; fixtures B–E with `EKOS_TALEND_FIXTURE_*`; the corpus with `EKOS_CORPUS_DIR`, against the ratchet `known-dbt-parse-failures.txt` |
| `tools/corpus-eval/scoreboard.json` | committed baseline |

---

## Implementation details worth remembering

- **The dbt project is the real one.** `dbt::assemble` = `ekos_lakehouse_silver::files(plan)` (the dbt part of
  `lakehouse generate`: `dbt_project.yml`, profile, schema macro, generic tests, silver models) + the translation's
  files. No stub for a missing ref, group or macro.
- **dbt needs the Trino adapter.** `EKOS_DBT` points at one (`.local/dbt`, `uv venv` + `dbt-trino==1.11.0`); the
  system `dbt` (databricks/spark only) is detected and skipped with the reason. Usage statistics off.
- **PostgreSQL mode is in memory.** The first `<type>NAME</type>` of each `<connection>` whose NAME is upper-case is
  switched when NAME is in `to_pg.py`'s list; files are never copied or changed.
- **Symbolic links are not followed** (Talend and Pentaho walks).
- **The cascade rule is `rootcause.py`'s regex, hand-parsed:** `(input `X` is not translated(; )?)+` and nothing
  else, «depends on» anywhere, «the step only receives rows» at the start, or a gap starting with «input».
- **Talend packages are keyed by the project's path**, not its label.
- **A full run takes about 25 minutes**, almost all of it in 126 `dbt parse` calls (dbt's start-up dominates).

---

## Decisions

- **The known-failures list is a ratchet.** The gate fails on an unlisted failure *and* on a listed package that
  parses, so the list only shrinks. S2 empties it. The alternative, a gate that is red until S2, would have made
  every `cargo test` with the corpus set fail for a reason everyone already knows.
- **No sqlglot second parse.** The translators already gate every model through Trino's grammar (`gate_hits`).
- **Native-mode Pentaho is scored too** (`pentaho/…` rows), but the headline is PostgreSQL mode, as on 6 Dec.

---

## Knowledge Captured

- **Three ways the 6 Dec harness disagreed with itself, all found by reproducing it:**
  1. `pentaho-kettle` was only its `assemblies/samples` (144 files); the checkout has 406 `.ktr`/`.kjb` files,
     the rest the engine's own test resources. Now `path = "assemblies/samples"`.
  2. tranSMART-ETL has a directory symlink (`Postgres/GPL-1.0`). The Rust walk followed it (1 294 files), Python's
     `os.walk` in `to_pg.py` did not (1 118), so native and PostgreSQL mode read different packages. Neither walk
     follows links now.
  3. Packages were written to `<corpus>/<project label>`. 8 AODN/EEA projects share a label with another, so their
     packages overwrote each other: 90 checked of 99 translated (`ex-talend-utbm` has no model). The same four fail.
- **dbt refuses a model whose `group` is not defined** (`Invalid group 'gold', expected one of []`). Pentaho model
  YAML says `group: gold`; nothing the lakehouse generates defines it. The harness's stub `_groups.yml` defined
  it, so 2 packages passed there and fail here (monitoramentopde, SICONV-Analytics). Added to S2 as D5. The
  other four Pentaho failures are D1 (an enabled model reads a disabled one).
- **A short commit cannot be fetched with `--depth 1`.** Resolve it once (`gh api repos/<r>/commits/<short>`).
- **GitHub's licence API reports the default branch, not a commit,** and only a root file named like `LICENSE`.
  The fetch script lists licence files case-insensitively at the commit (openiz has `License.rtf`).

---

## Files Changed

| File | Change summary |
|---|---|
| `Cargo.toml` | member `tools/corpus-eval` |
| `.gitignore` | `/.local/` |
| `scripts/corpus-fetch.sh` | new |
| `tools/corpus-eval/*` | new crate, `corpus.toml`, `scoreboard.json`, `known-dbt-parse-failures.txt`, README |
