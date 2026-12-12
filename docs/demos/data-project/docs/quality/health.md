---
title: "Pipeline health"
order: 64
ekos_generated: true
doc_id: DQ-RULES
purpose: "Every rule with id, dimension, threshold, severity, kind and last result."
owner: "Data Steward"
status: generated
version: 1.8fdc32
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Pipeline health

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

One state per table and layer, with the facts that put it there: `healthy`, `late`, `unverified` (a control missed), `failing`, `schema_pending` (an open change proposal).

| Table | Layer | State | Evidence | Cause | Last success | Last run |
|---|---|---|---|---|---|---|
| public.actor | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 104 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.address | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 103 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.category | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 103 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.city | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 103 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.country | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 98 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.customer | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 96 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.film | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 97 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.film_actor | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 96 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.film_category | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 92 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.film_embedding | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 91 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.inventory | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 90 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.language | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 89 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.payment | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 86 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.rental | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 84 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.staff | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 84 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.store | bronze | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 83 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 |  | 2026-12-12 06:12 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| gold.rentals_by_customer_month | gold | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| gold.revenue_by_customer_month | gold | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.actor | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.address | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.category | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.city | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.country | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.customer | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.film | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.film_actor | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.film_category | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.film_embedding | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.inventory | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.language | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.payment | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.rental | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.staff | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
| public.store | silver | ✅ healthy | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago |  | 2026-12-12 06:13 UTC | 92a00754-d5f4-4408-9704-958dbfcad7d6 |
