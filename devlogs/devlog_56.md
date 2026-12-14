# Devlog 56 — `lakehouse docs generate --narrate`

**Date:** 2026-12-14
**PRs:** — (direct to main)
**Branch:** main

---

## Summary

`lakehouse docs generate` gains `--narrate` and `--allow-metered` (EKOS RFC 0298 narration). Before, narration
was only on `ekos docs generate --layout data-project`, and a narrated run of a lakehouse project had to call
it by hand — without the target-catalog exclusion `estate_config` adds, so bronze (`iceberg.*`) was documented
as source (found recording the EKOS + AI documentation video, EKOS devlog_403). EKOS is moved to 0fa6b941
(claim-check lead-ins and connectives; a second generate writes nothing).

## What was built
| Component | Change |
|---|---|
| `crates/lakehouse-ext/src/lib.rs` | `docs generate`: `--narrate`, `--allow-metered` (requires `--narrate`); about text says what it writes |
| `crates/lakehouse-ext/src/docs.rs` | `generate` → `docs_project::generate_with(…, Some(Narration { allow_metered }))` on the same config |
| `Cargo.lock` | EKOS 0fa6b941 |

## Knowledge Captured
- The model comes from `[llm]` in the project's `ekos.toml`; `[llm]` there also turns on per-file SQL model
  calls at `recover`, so for narration only, give the narrating run its own config (`--config`) or accept them.
- A metered provider needs `--allow-metered`; the check runs before any work.
