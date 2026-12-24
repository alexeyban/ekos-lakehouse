# Devlog 83 — every Superset chart and dashboard in the catalog, with lineage (EKOS RFC 0319, P7.10)

**Date:** 2026-12-24
**Branch:** main

## Summary

`lakehouse dashboards sync` now records every dashboard and chart Superset holds, whoever made them, as ledger
objects. A chart's edges link it to the tables it reads and the dashboards it is on. EKOS's catalog (EKOS
f849c567) makes them assets in a `bi` layer, so a dashboard EKOS did not publish appears in catalog search and
downstream of the tables it reads. On the Dolibarr estate, a dashboard made by hand appeared in the catalog and
downstream of bronze `llx_facturedet` and of the gold model. A second sync wrote nothing. Deleting it in Superset
removed it from the catalog at the next sync.

---

## P7.10

### What was built

| Part | Does |
| --- | --- |
| `bi_assets::read_all` | every dashboard (`/api/v1/dashboard/`), its charts (`/dashboard/<id>/charts`), every chart (`/api/v1/chart/`, standalone ones included) and each chart's dataset once (`/dataset/<id>`: its SQL's tables, or its own table) |
| `bi_assets::targets` | what a read names in the ledger, by name only: the live table (in the schema the read names, matched on `owner`), a dbt model of that name, and for a gold mart its `gold__<mart>` model and its `LakehouseMart` |
| `bi_assets::plan` (pure) | `LakehouseDashboard` / `LakehouseChart` objects keyed by Superset id (`lakehouse-bi:superset:<kind>:<id>`), written only when their name or properties changed (the run id is not a change); `ReadsFrom` chart → each target and `FeedsInto` chart → dashboard, deterministic ids, written only when new; one `removed` version for what left Superset; reads nothing matched kept as `unresolved` |
| `dashboards sync` | runs it after the health records and reports counts and unresolved reads |

Health is unchanged: it still covers the dashboards `select` picks (`ekos` by default). The catalog sees all of
them.

### Live (Dolibarr, Superset 6.1.0)

- **First sync:** 3 dashboards and 4 charts (the demo dashboard, an empty one, and a test dashboard made by hand
  over the gold dataset P7.8 created). It wrote 7 objects and 20 edges: each chart reads the live gold table, both
  `gold__<mart>` models and the mart, plus 4 dashboard edges.
- **Second sync:** 0 objects, 0 edges.
- **Catalog:** `govern search --type dashboard` lists all three. `govern lineage --direction down` from
  `lakehouse/gold/gold__sales_by_product_month` reaches charts 1 and 4 and dashboards 2 and 3. From
  `lakehouse/bronze/doli_dolibarr.llx_facturedet`, depth 4 reaches the same four.
- **After deleting the test chart and dashboard in Superset:** 2 objects written (marked `removed`), and both were
  gone from the catalog.

### Decisions

- **Matching by name only, with every match kept.** A chart reading `gold_doli.sales_by_product_month` reads the
  live DuckDB table. That table is the gold model's output, and the model carries the upstream lineage, so all are
  linked. A read nothing matches is shown, never guessed.
- **The objects are the lakehouse's, the asset rules are EKOS's.** The kinds are `Lakehouse*` registry rows, kept
  outside the compile like the others.

---

## Knowledge Captured

- Superset's chart list (`/api/v1/chart/`) carries `datasource_id`/`datasource_type`, but not the dataset's SQL.
  Read each dataset once.
- From a live source table, the downstream walk passes through the code that writes it, and hits the 400-node cap
  before it reaches BI. From bronze it does not.

---

## Files Changed

| File | Change summary |
| --- | --- |
| `crates/lakehouse-ext/src/bi_assets.rs`, `bi_assets_tests.rs` | new |
| `crates/lakehouse-ext/src/lib.rs` | `dashboards sync` records BI assets |
| `Cargo.lock` | EKOS main f849c567 (the `bi` layer) |
