# Devlog 87 — deep links between marts and dashboards (EKOS RFC 0320 P7.16)

**Date:** 2026-12-24
**Branch:** main

## Summary

A mart's page in the console now lists the dashboards that read it, each opening in the console's BI page, and a
dashboard's health header in Superset links back to each mart its charts read. Both come from data already kept:
P7.10's chart and dashboard edges in the ledger, and the health chain of each chart.

## What was built

| Part | Does |
| --- | --- |
| `lakehouse marts dashboards --mart <m> [--json]` (class read) | the dashboards reading `gold__<m>` / the mart, via `ekos_govern::lineage::dashboards_reading`; each row's `open` is `/bi?path=/bi/superset/dashboard/<id>/` |
| marts page panel "Dashboards on this mart" | a table whose dashboard column is a link (`Column::link`, EKOS) into the BI page |
| `dashboards::header_with_marts`, `marts_of`, setting `console-pages-url` | the health header gains "in EKOS: [mart](…/marts?mart=…)" for each gold mart in the charts' chains |

## Live

On the Dolibarr workspace (`/mnt/discd/ekos-build/dolibarr`), `marts dashboards --mart sales_by_product_month`
returned "Dashboard for Owners Metrics" (Superset id 2) with its chart "Sales Per Month"; `extensions --json`
accepted the panel.

## Knowledge Captured

- A link column carries a pointer to a path **inside the workspace**; the console prefixes `/w/<id>` and refuses a
  scheme, `//` or whitespace, so a panel can never link out of the project.
