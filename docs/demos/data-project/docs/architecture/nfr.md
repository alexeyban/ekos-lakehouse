---
title: "Non-functional requirements"
order: 32
ekos_generated: true
doc_id: SA-NFR
purpose: "ISO/IEC 25010 characteristics with their target and what is measured."
owner: "Solution Architect"
status: generated
version: 2.e5b0cb
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Non-functional requirements

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

Quality characteristics (ISO/IEC 25010) with their target and what the evidence measures. Targets come from `[nfr]` or a matching `[sla]` entry in `lakehouse-docs.toml`; a dash means nobody set one.

| Characteristic | Measured |
|---|---|
| Performance | median 58.8 s, p95 59.2 s over 2 runs (wall time of a run) |
| Availability | not measured: no uptime probe in the evidence |
| Reliability | 0 failed of 66 recorded loads and builds |
| Freshness | 16 of 16 bronze tables healthy at collection |
| Correctness | 16 of 16 tables reconciled green |
| Scalability | largest last bronze load 51,061 rows (`public.payment`); a full load above 5000000 rows is flagged for a watermark (`full-refresh-max-rows`) |
| Security | 0 column(s) masked; 17 personal-data candidate(s) found |
| Maintainability | 7 of 7 `lakehouse check` metrics met |
| Observability | 34 table-layers with a health state |
| Cost | not measured |
| Recoverability | time travel 7d (Iceberg snapshots) |

## Freshness and reconciliation per bronze table

Age is the time from the last successful load to the evidence collection; a table is *late* after `late-after-minutes` (default 120).

Age at collection: 1 min (all 16 rows).

Health: ✅ healthy (all 16 rows).

Reconciliation: ✅ green (all 16 rows).

Planted control: detected (all 16 rows).

| Table |
|---|
| [public.actor](../source/data-model/other/actor.md) |
| [public.address](../source/data-model/other/address.md) |
| [public.category](../source/data-model/other/category.md) |
| [public.city](../source/data-model/other/city.md) |
| [public.country](../source/data-model/other/country.md) |
| [public.customer](../source/data-model/other/customer.md) |
| [public.film](../source/data-model/other/film.md) |
| [public.film_actor](../source/data-model/film/film_actor.md) |
| [public.film_category](../source/data-model/film/film_category.md) |
| [public.film_embedding](../source/data-model/film/film_embedding.md) |
| [public.inventory](../source/data-model/other/inventory.md) |
| [public.language](../source/data-model/other/language.md) |
| [public.payment](../source/data-model/other/payment.md) |
| [public.rental](../source/data-model/other/rental.md) |
| [public.staff](../source/data-model/other/staff.md) |
| [public.store](../source/data-model/other/store.md) |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="nfr-targets" -->
<!-- Targets nobody has set yet: availability window, cost ceiling, RPO / RTO. -->
<!-- /ekos:manual -->
