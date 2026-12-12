---
title: "Non-functional requirements"
order: 32
ekos_generated: true
doc_id: SA-NFR
purpose: "ISO/IEC 25010 characteristics with their target and what is measured."
owner: "Solution Architect"
status: generated
version: 1.c9ad90
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Non-functional requirements

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

Quality characteristics (ISO/IEC 25010) with their target and what the evidence measures. Targets come from `[nfr]` or a matching `[sla]` entry in `lakehouse-docs.toml`; a dash means nobody set one.

| Characteristic | Target | Measured |
|---|---|---|
| Performance | — | median 58.8 s, p95 59.2 s over 2 runs (wall time of a run) |
| Availability | — | not measured: no uptime probe in the evidence |
| Reliability | — | 0 failed of 66 recorded loads and builds |
| Freshness | — | 16 of 16 bronze tables healthy at collection |
| Correctness | — | 16 of 16 tables reconciled green |
| Scalability | — | largest last bronze load 51,061 rows (`public.payment`); a full load above 5000000 rows is flagged for a watermark (`full-refresh-max-rows`) |
| Security | — | 0 column(s) masked; 17 personal-data candidate(s) found |
| Maintainability | — | 7 of 7 `lakehouse check` metrics met |
| Observability | — | 34 table-layers with a health state |
| Cost | — | not measured |
| Recoverability | — | time travel 7d (Iceberg snapshots) |

## Freshness and reconciliation per bronze table

Age is the time from the last successful load to the evidence collection; a table is *late* after `late-after-minutes` (default 120).

| Table | Age at collection | Health | Reconciliation | Planted control |
|---|---|---|---|---|
| [public.actor](../source/tables/public.actor.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.address](../source/tables/public.address.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.category](../source/tables/public.category.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.city](../source/tables/public.city.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.country](../source/tables/public.country.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.customer](../source/tables/public.customer.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.film](../source/tables/public.film.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.film_actor](../source/tables/public.film_actor.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.film_category](../source/tables/public.film_category.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.film_embedding](../source/tables/public.film_embedding.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.inventory](../source/tables/public.inventory.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.language](../source/tables/public.language.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.payment](../source/tables/public.payment.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.rental](../source/tables/public.rental.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.staff](../source/tables/public.staff.md) | 1 min | ✅ healthy | ✅ green | detected |
| [public.store](../source/tables/public.store.md) | 1 min | ✅ healthy | ✅ green | detected |

## Targets

<!-- ekos:manual id="nfr-targets" -->
_Targets nobody has set yet: availability window, cost ceiling, RPO / RTO._
<!-- /ekos:manual -->
