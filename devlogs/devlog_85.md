# Devlog 85 — the Capture module and the console's modules (EKOS RFC 0320, P7.13)

**Date:** 2026-12-24
**Branch:** main

## Summary

The lakehouse's console pages now sit in the console's modules (EKOS d81c9c86): Lakehouse, BI (the trace and
dashboard change pages) and a new Capture page for ekos-cdc. Capture is shown only where ekos-cdc is configured,
installed and has tables to stream: `lakehouse cdc health` says so, and the console asks it. On the Dolibarr
estate the Capture group appeared, with `dolibarr_db` 6 ms behind the source at its last progress. On `idemsales`,
which has a lakehouse but no ekos-cdc, there was no Capture group. That is RFC 0320's exit for P7.13.

---

## P7.13

### What was built

| Part | Does |
| --- | --- |
| `lakehouse cdc health [--json]` (class read) | `{"ok", "reason"}`: `[extensions.lakehouse.cdc]` configured, its binary found (a path, or a name on `PATH`), and at least one table of the deployed plan in mode `cdc`. Reads no ledger: the menu asks it |
| `lakehouse cdc overview [--json]` (class read) | per source the newest `LakehouseCdcProgress` (when, minutes since, lag, offset, events) and the stored position; the streamed tables with their last events; the last preflight (when, passed, missing checks, error) and its DBA script |
| `lakehouse cdc preflight` | now keeps its result in `preflight.json` beside the configuration, for the page |
| console page `capture` | module `capture`, health `lakehouse cdc health --json`; panels: sources, tables streamed, last preflight, DBA script; action: run the preflight |
| every other page | `module`: `lakehouse`, or `bi` for `trace` and `dashboard-change` |

### Decisions

- **No start or stop on the page.** RFC 0320 puts starting and stopping capture through ekos-flow, which has no
  such control yet. The page only shows, and runs the preflight.
- **Health without the ledger.** The check is asked whenever the menu loads (the console keeps the answer a
  minute), so it reads only the settings, the binary's path and the lock file.

---

## Knowledge Captured

- A `ConsolePage` literal written without `..Default::default()` breaks when EKOS adds a field (six pages here).
  New pages should end with `..Default::default()`.
- The overview reads the whole ledger: 5.7 s on Dolibarr's 83,210 objects in release, inside a panel's 20 s.

---

## Files Changed

| File | Change summary |
| --- | --- |
| `crates/lakehouse-ext/src/cdc.rs` | `overview`, `health`, `installed`, `save_preflight`; tests |
| `crates/lakehouse-ext/src/console.rs` | `capture_page`; modules on every page |
| `crates/lakehouse-ext/src/lib.rs` | catalogue rows |
| `Cargo.lock` | EKOS main d81c9c86 (`ConsolePage.module`, `.health`) |
