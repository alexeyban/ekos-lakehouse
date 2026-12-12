---
title: "Logic"
order: 5
ekos_generated: true
ekos_estate_version: 5
doc_id: SRC-LOGIC
purpose: "Routines, views and triggers of the source and what they read and write."
owner: "Data Architect"
status: generated
version: 2.fe9071
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Logic

9 routine(s); a name defined in the database and in files is shown once, the database's first.

origin: live (all 9 rows).

| routine | language | fidelity | reads |
|---|---|---|---|
| [public.film_in_stock](../../source/logic/public.film_in_stock.md) | sql | signature | inventory |
| [public.film_not_in_stock](../../source/logic/public.film_not_in_stock.md) | sql | signature | inventory |
| [public.get_customer_balance](../../source/logic/public.get_customer_balance.md) | plpgsql | statements | film, inventory, payment, rental |
| [public.inventory_held_by_customer](../../source/logic/public.inventory_held_by_customer.md) | plpgsql | statements | rental |
| [public.inventory_in_stock](../../source/logic/public.inventory_in_stock.md) | plpgsql | statements | inventory, rental |
| [public.last_day](../../source/logic/public.last_day.md) | sql | signature |  |
| [public.last_updated](../../source/logic/public.last_updated.md) | plpgsql | statements |  |
| [public.rewards_report](../../source/logic/public.rewards_report.md) | plpgsql | statements | tmpcustomer |
| [public._group_concat](../../source/logic/public._group_concat.md) | sql | signature |  |
