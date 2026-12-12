---
title: "Scope"
order: 2
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.98b5b6
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Scope

Why each table is, or is not, a core entity of the guide, and which source objects the lakehouse does not load and why.

## Core entities and why

| table | score | why |
|---|---|---|
| [CUSTOMER](../guide/entities/customer.md) | 7.1 | read by the mart(s) gold__rentals_by_customer_month; 2 table(s) point to it; 999 row(s) when profiled |
| [RENTAL](../guide/entities/rental.md) | 6.8 | read by the mart(s) gold__rentals_by_customer_month; 1 table(s) point to it; 51805 row(s) when profiled |
| [PAYMENT](../guide/entities/payment.md) | 5.8 | read by the mart(s) gold__revenue_by_customer_month; 51061 row(s) when profiled |
| [FILM](../guide/entities/film.md) | 2.8 | 4 table(s) point to it; 1000 row(s) when profiled |
| [ADDRESS](../guide/entities/address.md) | 2.5 | 3 table(s) point to it; 1003 row(s) when profiled |
| [STORE](../guide/entities/store.md) | 2.5 | 3 table(s) point to it; 500 row(s) when profiled |
| [STAFF](../guide/entities/staff.md) | 2.1 | 2 table(s) point to it; 1500 row(s) when profiled |
| [INVENTORY](../guide/entities/inventory.md) | 1.6 | 1 table(s) point to it; 4581 row(s) when profiled |
| [CITY](../guide/entities/city.md) | 1.5 | 1 table(s) point to it; 600 row(s) when profiled |
| [ACTOR](../guide/entities/actor.md) | 1.4 | 1 table(s) point to it; 200 row(s) when profiled |
| [COUNTRY](../guide/entities/country.md) | 1.3 | 1 table(s) point to it; 109 row(s) when profiled |
| [CATEGORY](../guide/entities/category.md) | 1.2 | 1 table(s) point to it; 16 row(s) when profiled |
| [LANGUAGE](../guide/entities/language.md) | 1.1 | 1 table(s) point to it; 6 row(s) when profiled |
| [FILM_ACTOR](../guide/entities/film_actor.md) | 0.6 | 5462 row(s) when profiled |
| [FILM_CATEGORY](../guide/entities/film_category.md) | 0.6 | 2367 row(s) when profiled |
| [FILM_EMBEDDING](../guide/entities/film_embedding.md) | 0.5 | 1000 row(s) when profiled |

0 other business table(s) are tier 2 (a reference page each); 0 table(s) of other classes (configuration, logs, translations, transient data) are tier 3. 55 partition(s) are documented with their parent table. The score adds 5 for a table a mart reads, 4 for a document with a lifecycle, 2 for the header of line records, up to 3 for the tables that point to it and up to 1 for its rows; only business tables (and tables no review has classed yet) are ranked. The whole ranking is `_model/ranking.json`.

## Not in the lakehouse

- **8 view(s)** are not loaded: the lakehouse loads tables, and silver and gold rebuild what a view computes. Among them: `ACTOR_INFO`, `CUSTOMER_LIST`, `FILM_LIST`, `NICER_BUT_SLOWER_FILM_LIST`, `RENTAL_BY_CATEGORY`, `SALES_BY_FILM_CATEGORY` and 2 more.
- **55 partition(s)** are not loaded on their own: a partition's rows are read through its parent table. Among them: `PAYMENT_P2022_01`, `PAYMENT_P2022_02`, `PAYMENT_P2022_03`, `PAYMENT_P2022_04`, `PAYMENT_P2022_05`, `PAYMENT_P2022_06` and 49 more.
