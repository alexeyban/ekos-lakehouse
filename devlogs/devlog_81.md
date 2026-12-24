# Devlog 81 — datasets that describe themselves: each gold mart's Superset dataset from the ledger (EKOS RFC 0319, P7.8)

**Date:** 2026-12-24
**Branch:** main

## Summary

`lakehouse dashboards datasets` gives every gold mart the pipeline repository describes a dataset in Superset. It
writes the mart's description, its columns' descriptions and one metric per measure that rolls up. It also writes
owners and a certification when the governance catalog (ekos-govern) has them. Only fields that differ are written,
so a second run writes nothing. A change made in Superset's screens to a field EKOS owns is put back, and a person's
own metric or certification is kept. On the Dolibarr estate (Superset 6.1.0), the three marts got their datasets, the
second run was "unchanged" for all three, and a description edited by hand was put back on the next run.

---

## P7.8 — `lakehouse dashboards datasets`

### What was built

| Part | Does |
| --- | --- |
| `crates/lakehouse-ext/src/dataset_sync.rs` | `desired` (pure: a mart + products + domains → what its dataset should say), `plan` (pure: Superset's current dataset → the `PUT` body, or none), `match_owners`, `sync` (I/O through `SupersetApi`), `record` (a `LakehouseMetric` `dataset_sync` fact per dataset written) |
| `lakehouse dashboards datasets [--dry-run] [--json]` | catalogue class `external`; writing needs `superset-datasets = true` in `[extensions.lakehouse.dashboards]`, like `publish-health`'s `superset-header` |
| `DashboardsSettings::superset_datasets` | the new switch, default off |
| dependency `ekos-govern` (EKOS main) | `products::latest`, `domains::latest` for owners and certification |
| `dataset_sync_tests.rs` | 7 tests, including an in-memory Superset with the REST API's replace-the-list semantics: a second run sends no request, drift is put back, a person's metric and certification stay, a dry run writes nothing |

### What the dataset says

- **Description:** the specification's prose plus one line saying EKOS maintains it from `marts/<mart>.md`.
- **Columns:** each dimension's and measure's definition as written (`sum of llx_facturedet.total_ht`).
- **Metrics:** `sum` and `count` roll up as `SUM(<measure>)`, and `min` and `max` as themselves. An average or a
  distinct count does not roll up from the mart's rows, so it is named as skipped rather than given a wrong metric.
  EKOS's metrics carry `extra = {"ekos_measure": "<name>"}`. A metric without the mark is someone else's and is never
  rewritten, even when it has a measure's name.
- **Owners:** the data product's owner, else its domain's owners. Each is matched to Superset's `related/owners` by
  full name, e-mail or the part of the e-mail before `@`. A name that matches no user, or more than one, is reported
  and not written. When the catalog names nobody, the owners are left as they are.
- **Certification:** `EKOS (data product)` when the product's publication names its current version and the model
  was built from the approved specification. EKOS removes only its own certification.

### Implementation details worth remembering

- **Superset's dataset `PUT` replaces its `columns` and `metrics` lists** (`DatasetDAO.update_columns` /
  `update_metrics` delete every row whose id is not in the list). Read in the 6.1.0 image. So `plan` sends every
  existing column and metric back with its `id`, and only when one of them changed.
- **A dataset's certification lives in its `extra` JSON** (`{"certification": {"certified_by", "details"}}`), unlike
  a dashboard's two top-level fields. Other keys in `extra` are kept.
- **Finding the dataset:** a physical dataset (no `sql`) with `table_name` = the mart, on the configured database and
  schema. The forks' and the bundles' virtual datasets are never touched.

### Decisions

- **Owners and certification come from ekos-govern, not from the specification.** A product's owner is a person's
  statement in the catalog. The Dolibarr estate has no products yet, and writing one is the owner's act, so the live
  run reports "the catalog names no owner" for each mart. The owner path is covered by the tests.
- **One switch, off by default:** nothing in Superset changes unless the workspace allows it. The same rule as
  `publish-health`.

---

## Knowledge Captured

- Superset's dataset update API deletes columns and metrics left out of the list. Never send a partial list.
- Superset adds a `count` metric (`COUNT(*)`) to a new physical dataset. It has no EKOS mark, so it is kept.
- Live on Superset 6.1.0 + DuckDB gold: the `sales` and `lines` metrics on `sales_by_product_month` answered
  393,311.60 over 1,098 lines through `/api/v1/chart/data`.

---

## Files Changed

| File | Change summary |
| --- | --- |
| `crates/lakehouse-ext/src/dataset_sync.rs`, `dataset_sync_tests.rs` | new |
| `crates/lakehouse-ext/src/dashboard_cli.rs` | `datasets` |
| `crates/lakehouse-ext/src/lib.rs` | subcommand, catalogue row, module |
| `crates/lakehouse-ext/src/dashboards.rs` | `superset-datasets` setting |
| `Cargo.toml`, `crates/lakehouse-ext/Cargo.toml`, `Cargo.lock` | `ekos-govern`; EKOS pin moved to main `a05a62aa` |
