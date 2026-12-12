---
title: "Pipeline health"
order: 64
ekos_generated: true
doc_id: DQ-RULES
purpose: "Every rule with id, dimension, threshold, severity, kind and last result."
owner: "Data Steward"
status: generated
version: 2.352c60
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Pipeline health

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

One state per table and layer, with the facts that put it there: `healthy`, `late`, `unverified` (a control missed), `failing`, `schema_pending` (an open change proposal).

State: ✅ healthy (all 34 rows).

Last run: 92a00754-d5f4-4408-9704-958dbfcad7d6 (all 34 rows).

| Table | Layer | Evidence | Last success |
|---|---|---|---|
| public.actor | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 104 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.address | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 103 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.category | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 103 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.city | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 103 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.country | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 98 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.customer | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 96 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.film | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 97 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.film_actor | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 96 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.film_category | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 92 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.film_embedding | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 91 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.inventory | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 90 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.language | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 89 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.payment | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 86 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.rental | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 84 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.staff | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 84 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| public.store | bronze | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 83 s ago<br>reconciled green at 92a00754-d5f4-4408-9704-958dbfcad7d6 | 2026-12-12 06:12 UTC |
| gold.rentals_by_customer_month | gold | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago | 2026-12-12 06:13 UTC |
| gold.revenue_by_customer_month | gold | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago | 2026-12-12 06:13 UTC |
| public.actor | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago | 2026-12-12 06:13 UTC |
| public.address | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago | 2026-12-12 06:13 UTC |
| public.category | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago | 2026-12-12 06:13 UTC |
| public.city | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago | 2026-12-12 06:13 UTC |
| public.country | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago | 2026-12-12 06:13 UTC |
| public.customer | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago | 2026-12-12 06:13 UTC |
| public.film | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago | 2026-12-12 06:13 UTC |
| public.film_actor | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago | 2026-12-12 06:13 UTC |
| public.film_category | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 46 s ago | 2026-12-12 06:13 UTC |
| public.film_embedding | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago | 2026-12-12 06:13 UTC |
| public.inventory | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago | 2026-12-12 06:13 UTC |
| public.language | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago | 2026-12-12 06:13 UTC |
| public.payment | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago | 2026-12-12 06:13 UTC |
| public.rental | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago | 2026-12-12 06:13 UTC |
| public.staff | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago | 2026-12-12 06:13 UTC |
| public.store | silver | last run 92a00754-d5f4-4408-9704-958dbfcad7d6 ok 45 s ago | 2026-12-12 06:13 UTC |
