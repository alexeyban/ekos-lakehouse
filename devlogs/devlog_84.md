# Devlog 84 — a dashboard change started from the dashboard (EKOS RFC 0319, P7.11)

**Date:** 2026-12-24
**Branch:** main

## Summary

RFC 0258's change flow can now be reached from the dashboard. The health header on each Superset dashboard ends
with "ask for a change", which opens a new console page, "Change a dashboard", already on that dashboard. There a
person adopts it (if EKOS did not publish it), previews and asks for a change in words, opens the review and
requests the merge. `change`, `versions` and `branches` take the dashboard by its Superset id, so a link needs no
bundle key. Live on Dolibarr, a change asked for in words ("Show sales per month as a bar chart", drafted by a 7B
local model) became a copy on a branch. Its review showed line → bar, and its merge request was open on the page.
The live run also found that a change asking for what a chart already shows published a copy; it now publishes
nothing.

---

## P7.11

### What was built

| Part | Does |
| --- | --- |
| `--superset-dashboard <id>` on `dashboards change`, `versions`, `branches` | `dashboard_cli::key_of_superset`: the main-line bundle published or adopted from that Superset dashboard; none → "adopt it first" with the command |
| `lakehouse dashboards list [--json]` (class read) | every Superset dashboard the ledger holds (P7.10's objects), joined with the bundles: key, author, state, open branches |
| console page `dashboard-change` | selections: the dashboard (`superset-dashboard`), then a change (`branch`); panels: dashboards, changes asked for (with the merge request), versions; actions: adopt, preview, ask, show the review, request the merge, merge (class review) |
| `console-change-url` | the health header adds `[ask for a change](<url>?superset-dashboard=<id>)` |
| `change`: status `unchanged` | when no chart's presentation or request and not the title would change: no version, no branch, no copy |

### Live (Dolibarr, Superset 6.1.0; Superset metadata and the pipeline's HEAD saved first)

- **Adopting dashboard 2** (`adopt --superset-id 2`) wrote `adopted-2`. Its three charts resolved to terms over
  the DuckDB gold marts.
- **A no-op change** ("viz: line" on a chart that was already a line chart) was published as a copy before the
  fix. After it, the same change returns `unchanged`.
- **A change in words, from a second person:** with `[llm.tasks.requirements]` routed to local Ollama, the 3B
  model gave no valid change in 3 attempts, and nothing was changed. The 7B model (Arctic-Text2SQL-R1) drafted
  viz line → bar plus a `group_by` nobody asked for; the preview shows both. Asked for, it became branch
  `ekos/dash/adopted-2/c4e531` with copy `/superset/dashboard/3/`, and the original was untouched. Request-merge →
  open. The review lists both term changes.
- **The page** (scratch console, token mode): opened at `?superset-dashboard=2`, it showed the open change with
  its merge request, and the adoption as version 1.
- **The header** of dashboard 2 now ends with the "ask for a change" link.
- **Undone afterwards:** branches closed (copies and their datasets gone), the pipeline reset to `db10405`, the
  test's merge requests moved aside. Superset is back to dashboards 1 and 2 and datasets 1–6.

### Seen, not changed

- The review's row preview reads through Trino, which was not running. On this estate gold is DuckDB, so Trino
  could not read it anyway: the review shows the error in place of rows. This is the same open point as `auto`
  terms on DuckDB gold (P7.7).
- A presentation-only change is published without reconciliation, as RFC 0258 allows. The page's text now says
  that only a change to what a chart counts must reconcile.

---

## Knowledge Captured

- The change model (`requirements` task) defaults to the metered route. A demo must route it to a local model,
  and a 3B model cannot follow the delta schema, so use 7B.
- A local model adds terms nobody asked for (here a `group_by`). The preview and the review show every term
  change, which is why both exist.

---

## Files Changed

| File | Change summary |
| --- | --- |
| `crates/lakehouse-ext/src/dashboard_cli.rs` | `--superset-dashboard`, `key_of_superset`, `list_json` |
| `crates/lakehouse-ext/src/dashboard_change.rs`, tests | `unchanged`; tests for the lookup, the list and the no-op |
| `crates/lakehouse-ext/src/console.rs` | the `dashboard-change` page |
| `crates/lakehouse-ext/src/dashboards.rs` | `console-change-url`, the header link |
| `crates/lakehouse-ext/src/lib.rs` | `dashboards list` |
