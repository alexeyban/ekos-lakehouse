---
title: "Data classification"
order: 73
ekos_generated: true
doc_id: GOV-CLASS
purpose: "Public, Internal, Confidential or Restricted per column, table and source."
owner: "Data Protection Officer"
status: generated
version: 2.204722
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Data classification

Four levels: **Public**, **Internal**, **Confidential**, **Restricted**. A column with an approved mask is Restricted; a personal-data candidate of the classifier that nobody has reviewed yet is Confidential, marked *pending review*; any other column takes the project default (**Internal**, `[governance] default-class`). A person overrides one column in `[governance.classification]` with a reason. A table takes the highest class of its columns; a silver or gold column the highest class of the source columns it comes from (a masked value is still personal data); the source system the highest class of its tables.

**Source system (PostgreSQL 18 (Pagila sample database)): Confidential.**

| Class | Source columns | Source tables |
|---|---|---|
| Restricted | 0 | 0 |
| Confidential | 17 | 5 |
| Internal | 77 | 11 |
| Public | 0 | 0 |

## Source tables

| Table | Class | Columns above the default |
|---|---|---|
| [public.actor](../source/data-model/other/actor.md) | Confidential | `first_name`, `last_name` |
| [public.address](../source/data-model/other/address.md) | Confidential | `address_id`, `address`, `address2`, `postal_code`, `phone` |
| [public.category](../source/data-model/other/category.md) | Internal | — |
| [public.city](../source/data-model/other/city.md) | Internal | — |
| [public.country](../source/data-model/other/country.md) | Internal | — |
| [public.customer](../source/data-model/other/customer.md) | Confidential | `first_name`, `last_name`, `email`, `address_id` |
| [public.film](../source/data-model/other/film.md) | Internal | — |
| [public.film_actor](../source/data-model/film/film_actor.md) | Internal | — |
| [public.film_category](../source/data-model/film/film_category.md) | Internal | — |
| [public.film_embedding](../source/data-model/film/film_embedding.md) | Internal | — |
| [public.inventory](../source/data-model/other/inventory.md) | Internal | — |
| [public.language](../source/data-model/other/language.md) | Internal | — |
| [public.payment](../source/data-model/other/payment.md) | Internal | — |
| [public.rental](../source/data-model/other/rental.md) | Internal | — |
| [public.staff](../source/data-model/other/staff.md) | Confidential | `first_name`, `last_name`, `address_id`, `email`, `password` |
| [public.store](../source/data-model/other/store.md) | Confidential | `address_id` |

## Columns not at the default

Class: Confidential (all 17 rows).

| Column | Why |
|---|---|
| `public.actor.first_name` | classifier candidate `personname`, *pending review* |
| `public.actor.last_name` | classifier candidate `personname`, *pending review* |
| `public.address.address` | classifier candidate `postaladdress`, *pending review* |
| `public.address.address2` | classifier candidate `postaladdress`, *pending review* |
| `public.address.address_id` | classifier candidate `postaladdress`, *pending review* |
| `public.address.phone` | classifier candidate `phone`, *pending review* |
| `public.address.postal_code` | classifier candidate `postaladdress`, *pending review* |
| `public.customer.address_id` | classifier candidate `postaladdress`, *pending review* |
| `public.customer.email` | classifier candidate `email`, *pending review* |
| `public.customer.first_name` | classifier candidate `personname`, *pending review* |
| `public.customer.last_name` | classifier candidate `personname`, *pending review* |
| `public.staff.address_id` | classifier candidate `postaladdress`, *pending review* |
| `public.staff.email` | classifier candidate `email`, *pending review* |
| `public.staff.first_name` | classifier candidate `personname`, *pending review* |
| `public.staff.last_name` | classifier candidate `personname`, *pending review* |
| `public.staff.password` | classifier candidate `credential`, *pending review* |
| `public.store.address_id` | classifier candidate `postaladdress`, *pending review* |

## Silver and gold datasets

| Dataset | Layer | Class | Columns above the default |
|---|---|---|---|
| [public__actor](../target/silver/tables/public__actor.md) | silver | Confidential | `first_name`, `last_name` |
| [public__address](../target/silver/tables/public__address.md) | silver | Confidential | `address_id`, `address`, `address2`, `postal_code`, `phone` |
| [public__category](../target/silver/tables/public__category.md) | silver | Internal | — |
| [public__city](../target/silver/tables/public__city.md) | silver | Internal | — |
| [public__country](../target/silver/tables/public__country.md) | silver | Internal | — |
| [public__customer](../target/silver/tables/public__customer.md) | silver | Confidential | `first_name`, `last_name`, `email`, `address_id` |
| [public__film](../target/silver/tables/public__film.md) | silver | Internal | — |
| [public__film_actor](../target/silver/tables/public__film_actor.md) | silver | Internal | — |
| [public__film_category](../target/silver/tables/public__film_category.md) | silver | Internal | — |
| [public__film_embedding](../target/silver/tables/public__film_embedding.md) | silver | Internal | — |
| [public__inventory](../target/silver/tables/public__inventory.md) | silver | Internal | — |
| [public__language](../target/silver/tables/public__language.md) | silver | Internal | — |
| [public__payment](../target/silver/tables/public__payment.md) | silver | Internal | — |
| [public__rental](../target/silver/tables/public__rental.md) | silver | Internal | — |
| [public__staff](../target/silver/tables/public__staff.md) | silver | Confidential | `first_name`, `last_name`, `address_id`, `email`, `password` |
| [public__store](../target/silver/tables/public__store.md) | silver | Confidential | `address_id` |
| [gold__rentals_by_customer_month](../target/gold/marts/rentals_by_customer_month.md) | gold | Confidential | `customer_email` |
| [gold__revenue_by_customer_month](../target/gold/marts/revenue_by_customer_month.md) | gold | Internal | — |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="classification-handling" -->
<!-- What each class allows: who may read it, where it may be copied, how long it is kept. -->
<!-- /ekos:manual -->
