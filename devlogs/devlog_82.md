# Devlog 82 — where a dashboard number comes from: the trace from a Superset chart, its console page and the link on the chart (EKOS RFC 0319, P7.9)

**Date:** 2026-12-24
**Branch:** main

## Summary

A Superset chart now leads to its trace. `lakehouse dashboards sync` records the columns each chart's SQL uses, and
`lakehouse trace --superset-chart <id>` traces every measure the chart shows. The trace runs from the gold mart
through silver and bronze to the source column, the PHP that writes it and the migration scripts that changed it.
A new console page, "Where a number comes from", shows it. `publish-health` writes a link to that page into each
chart's description. On the Dolibarr estate, all three charts of the demo dashboard reach their source columns and
writing code, which is RFC 0319's exit for P7.9. Approved glossary terms now lead the dataset and column
descriptions as `[Term]`. A trace now reads the ledger once rather than two or three times: from a chart it takes
6 s in release, down from 17 s.

---

## P7.9

### What was built

| Part | Does |
| --- | --- |
| `ChartRecord.columns` (health) | the column names a chart's dataset SQL uses (`dashboards::sql_columns`, a sqlparser walk; an alias is not one), or, for a chart with a bundle, the mart columns its terms are served by |
| `trace::chart_target` | the one mart a chart reads and the measures of it the chart names; reading no mart, several, or naming no measure is an error that says which |
| `lakehouse trace --superset-chart <id> [--measure m] [--json]` | each measure traced; the JSON adds `hops` (all hops flat, with their measure) and `text` (the plain report) for the console |
| `lakehouse dashboards charts [--json]` (class read) | every recorded chart with what its trace follows, or why it cannot be traced |
| console page `trace` | params `superset-chart` from the charts table; panels: the charts, the chain (table), the full text |
| `console-trace-url` + `dashboards::with_trace_link` | `publish-health` keeps one line, last, in each chart's description: `Where this number comes from: <url>?superset-chart=<id>`; the rest of the description is a person's and is kept |
| glossary in `dataset_sync` | an approved term linked to `lakehouse/gold/gold__<mart>` or `…<mart>.<column>` leads that description as `[Term] `; drafts, changed and deprecated terms do not |
| `monitor::facts_from`, `dashboards::read_from` | the same readers over objects already read |

### Live (Dolibarr, Superset 6.1.0)

- `dashboards sync` recorded the columns of charts 1, 2 and 3.
- `trace --superset-chart` 1, 2 and 3 reached `llx_facturedet.total_ht`, `llx_facture.total_ttc` and
  `llx_facture_fourn.total_ht`. Each trace named the PHP methods that write the column (e.g.
  `factureligne.class.php:554` insert), with the mart's reconciliation and bronze's green run marked verified.
- `publish-health` wrote the link into all three charts. The second run left them alone.
- Through a scratch console (token mode, its own home, the release binary), a browser opened
  `/w/doli/x/lakehouse/trace?superset-chart=1` and showed chart 1's chain at once. Clicking chart 3 moved the URL to
  `?superset-chart=3`. The URL selection is the EKOS console's change (RFC 0319 §9.4).

### Decisions

- **The page is an extension page, not a new console route.** RFC 0319 named `/govern/trace`. An extension page
  needed no new console API, and its checks (read class, value options only) already apply. The one generic console
  change is that a page's selections can come from the URL.
- **The chart's measures come from its SQL's identifiers, intersected with the mart's measure names.** A
  fork-published chart has no bundle, and its SQL is the only record of what it shows.

---

## Knowledge Captured

- A debug `ekos-lakehouse` is too slow behind the console. Panel commands have a 20 s limit, and the debug trace
  took 77 s. Test console pages with a release binary.
- `publish-health` rewrites the dashboard header on every run while the state is `late`, because the header
  states the time since the last load. That is existing behaviour, not drift.
- Every `store.all_objects()` on the Dolibarr ledger (83,203 objects) costs about 5 s in release. Read it once per
  command and pass the slice.

---

## Files Changed

| File | Change summary |
| --- | --- |
| `crates/health/src/dashboard.rs` | `ChartRecord.columns` |
| `crates/lakehouse-ext/src/dashboards.rs` | `sql_columns`, `with_trace_link`, `console-trace-url`, `read_from`, chart links in `publish` |
| `crates/lakehouse-ext/src/trace.rs` | `chart_target`, `chart_rows` |
| `crates/lakehouse-ext/src/lib.rs` | `trace --superset-chart`, `dashboards charts`, `trace_one` (one ledger read) |
| `crates/lakehouse-ext/src/console.rs` | the `trace` page |
| `crates/lakehouse-ext/src/dataset_sync.rs`, tests | glossary prefixes |
| `crates/lakehouse-ext/src/monitor.rs` | `facts_from` |
| `crates/lakehouse-ext/src/dashboard_change.rs`, `dashboard_cli.rs` | bundle charts' columns; glossary terms read |
