---
title: "Reconciliation results"
order: 61
ekos_generated: true
doc_id: DQ-RULES
purpose: "Every rule with id, dimension, threshold, severity, kind and last result."
owner: "Data Steward"
status: generated
version: 2.10b600
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Reconciliation results

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

Each table is compared between the source and bronze on every run. A tier that agrees proves nothing unless the planted control — one deliberately altered row — is detected; a missed control marks the result **unverified**.

Verdict: ✅ green (all 16 rows).

Tiers: V1: ✅<br>V2: ✅<br>V3: ✅ (all 16 rows).

Control: fired (all 16 rows).

| Table | Not compared | Control detail |
|---|---|---|
| [public.actor](../source/data-model/other/actor.md) |  | one row's last_update changed in the query |
| [public.address](../source/data-model/other/address.md) |  | one row's last_update changed in the query |
| [public.category](../source/data-model/other/category.md) |  | one row's last_update changed in the query |
| [public.city](../source/data-model/other/city.md) |  | one row's last_update changed in the query |
| [public.country](../source/data-model/other/country.md) |  | one row's last_update changed in the query |
| [public.customer](../source/data-model/other/customer.md) |  | one row's uuid changed in the query |
| [public.film](../source/data-model/other/film.md) | special_features (text[]) | one row's length_hours changed in the query |
| [public.film_actor](../source/data-model/film/film_actor.md) |  | one row's last_update changed in the query |
| [public.film_category](../source/data-model/film/film_category.md) |  | one row's last_update changed in the query |
| [public.film_embedding](../source/data-model/film/film_embedding.md) | embedding (vector(20)) | one row's last_update changed in the query |
| [public.inventory](../source/data-model/other/inventory.md) |  | one row's last_update changed in the query |
| [public.language](../source/data-model/other/language.md) |  | one row's last_update changed in the query |
| [public.payment](../source/data-model/other/payment.md) |  | one row's uuid changed in the query |
| [public.rental](../source/data-model/other/rental.md) |  | one row's uuid changed in the query |
| [public.staff](../source/data-model/other/staff.md) |  | one row's picture changed in the query |
| [public.store](../source/data-model/other/store.md) |  | one row's last_update changed in the query |
