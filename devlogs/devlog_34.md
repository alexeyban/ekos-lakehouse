# Devlog 34 — Pentaho file inputs as lakehouse sources (EKOS RFC 0279, S3)

**Date:** 2026-12-07
**PRs:** none (direct to `main`); EKOS devlog_377 (RFC 0279)
**Branch:** `main`

---

## Summary

A Pentaho step that reads a file was a gap, the root cause of 1 017 steps on the corpus. It is now a source: the
file as landed in the lakehouse (`pentaho_files.<name>`, every field as text plus `ekos_file` / `ekos_line`), with
Kettle's own conversion of that text — trim, null-if, empty to null, if-null, format masks, decimal and grouping
symbols — written as SQL in the step's model. The landing spec the step states goes to `_pentaho_files.yml`
(`meta.ekos`). Pentaho (PostgreSQL mode) goes from **2 495 / 5 920 to 3 452 / 6 724** translated, TPC-DI from 48 %
to **85 %**, and no package stops parsing.

| Number | S2 | S3 |
|---|---|---|
| Pentaho translated, PostgreSQL mode | 2 495 / 5 920 | **3 452 / 6 724** |
| Pentaho translated, native | 1 099 / 5 050 | **2 071 / 5 860** |
| TPC-DI share | 48 % | **85 %** |
| monitoramentopde · packt-learning-pdi8 · pentaho-kettle samples | 368 · 42 · 226 | 631 · 162 · 365 |
| «file inputs are not translated yet» | 1 017 | **0** |
| `dbt parse` | 99/99 · 13/13 · 13/13 | unchanged |
| Talend | 2 048 / 3 520 | unchanged |

---

## What was built

| Part | What |
|---|---|
| `etl-rel` `SourceQuery::File(FileSource)` | name, path, `FileFormat` (delimited, fixed, excel, json, xml, file names), landing options, fields with where they are read and the expression over the landed text; `LANDED_FILE` / `LANDED_LINE` |
| `kettle-rel/src/files.rs` | `TextFileInput`, `CsvInput`, `ExcelInput`, `JsonInput`, `getXMLData`, `GetFileNames` → one source node; refusals each named: file name from a field (RFC 0285), no design-time value, error handling that drops rows, several file entries, `repeat`, currency/percent masks, four step types out of scope |
| `pentaho-dbt` | `Report.files` (one per reading step), shared table when two steps read a file the same way, `_pentaho_files.yml`, *Files to land* in the proposal, a question per landed table |
| `etl-dbt` | `sources_as_tables` (moved from `talend-dbt`) for the parse gate; `plannable_sql` puts the target catalog on `source()` |
| `kettle-rel` «no input» | file inputs never reach it now; its file branch is gone |
| `tests/files_live.rs` (opt-in `EKOS_TRINO_URL`) | landed text rows in Trino's memory catalog → the model's rows equal Kettle's, written by hand |

## Implementation details worth remembering

- **One node per step.** The conversions live in the source's fields, not in a projection node: Pentaho writes one
  report row per IR node, and a second node would count every file step twice.
- **Kettle's order matters:** trim, then null-if (on the trimmed text), then empty is null, then if-null, then
  the conversion. A number mask of only `#0.-` parses a plain number the same as no mask, so it stays exact.
- **Trino prints a double as `1.2345E3`** when cast to `varchar`: compare numbers as numbers.
- **What remains on file steps** (PostgreSQL mode): no design-time value 649 (tranSMART's per-study run parameters,
  577), drops-bad-rows 25, out of scope 26, name from a field 13.
- **A hidden bug surfaced:** TPC-DI's `MarketingNameplate` (`ScriptValueMod`, behind `Prospect.csv`) is generated for
  the first time and does not parse as Trino; the gate disables both copies (gate hits 0 → 2). For S10.

## Decisions

- Land as **text**, convert in the model: a loader that typed columns would have to repeat Kettle's conversion and
  would differ from it silently; this way the conversion is reviewed SQL.
- Run-time file names are refused, not guessed: they are orchestration (RFC 0285).
- Talend stays on its `files.<name>` SQL source for now; moving it is a golden-gated change of its own.

---

## Knowledge Captured

- Golden manifests: samples gained 56 files and AdventureWorks one model and the YAML; no existing model file
  changed. Recapture with `EKOS_PENTAHO_GOLDEN_CORPORA=samples=…:adventureworks=… EKOS_PENTAHO_GOLDEN=capture`.
- `trinodb/trino:483` ships the `memory` catalog: a throwaway container is enough for execution tests.

---

## Files Changed

| File | Change summary |
|---|---|
| `crates/etl-rel/src/model.rs` | `SourceQuery::File`, `FileSource`, `FileField`, `FileFormat`, landed columns |
| `crates/kettle-rel/src/{files,steps,build,lib}.rs`, `tests/ir.rs` | file lowering and its tests |
| `crates/pentaho-dbt/src/{lib,proposal}.rs`, `tests/{files,files_live}.rs`, `Cargo.toml` | `pentaho_files` sources, YAML, report, proposal; tests |
| `crates/pentaho-dbt/tests/golden/{samples,adventureworks}.txt` | recaptured (additions only) |
| `crates/etl-dbt/src/lib.rs`, `crates/talend-dbt/src/gates.rs` | `sources_as_tables` shared, catalog in `plannable_sql` |
| `tools/corpus-eval/scoreboard.json` | S3 numbers |
