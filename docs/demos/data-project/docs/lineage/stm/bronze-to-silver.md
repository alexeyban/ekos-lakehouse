---
title: "Source-to-target mapping: bronze → silver"
order: 53
ekos_generated: true
doc_id: PR-STM
purpose: "One row per target column - source, expression, type conversion, defaults, null handling, rules."
owner: "Data Engineer"
status: generated
version: 1.eb113f
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Source-to-target mapping: bronze → silver

Every silver column, parsed from the dbt SQL. Bronze row metadata (`_ekos_*`) is left out. Rule ids: [requirements and constraints](../../business/requirements.md), [business rules](../../business/business-rules.md).

| Target column | Source column | Expression | Type (source → target) | Default | Null handling | DQ tests | Rules |
|---|---|---|---|---|---|---|---|
| [public__actor.actor_id](../../target/silver/tables/public__actor.md) | `bronze_public.actor.actor_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | unique, not_null | CON-019, CON-035 |
| [public__actor.first_name](../../target/silver/tables/public__actor.md) | `bronze_public.actor.first_name` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-019 |
| [public__actor.last_name](../../target/silver/tables/public__actor.md) | `bronze_public.actor.last_name` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-019 |
| [public__actor.last_update](../../target/silver/tables/public__actor.md) | `bronze_public.actor.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-019 |
| [public__address.address_id](../../target/silver/tables/public__address.md) | `bronze_public.address.address_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | unique, not_null | CON-020, CON-036 |
| [public__address.address](../../target/silver/tables/public__address.md) | `bronze_public.address.address` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-020 |
| [public__address.address2](../../target/silver/tables/public__address.md) | `bronze_public.address.address2` | pass-through | `varchar` (same) | — | kept as is | — |  |
| [public__address.district](../../target/silver/tables/public__address.md) | `bronze_public.address.district` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-020 |
| [public__address.city_id](../../target/silver/tables/public__address.md) | `bronze_public.address.city_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__city.city_id | CON-020, CON-051 |
| [public__address.postal_code](../../target/silver/tables/public__address.md) | `bronze_public.address.postal_code` | pass-through | `varchar` (same) | — | kept as is | — |  |
| [public__address.phone](../../target/silver/tables/public__address.md) | `bronze_public.address.phone` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-020 |
| [public__address.last_update](../../target/silver/tables/public__address.md) | `bronze_public.address.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-020 |
| [public__category.category_id](../../target/silver/tables/public__category.md) | `bronze_public.category.category_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | unique, not_null | CON-021, CON-037 |
| [public__category.name](../../target/silver/tables/public__category.md) | `bronze_public.category.name` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-021 |
| [public__category.last_update](../../target/silver/tables/public__category.md) | `bronze_public.category.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-021 |
| [public__city.city_id](../../target/silver/tables/public__city.md) | `bronze_public.city.city_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | unique, not_null | CON-022, CON-038 |
| [public__city.city](../../target/silver/tables/public__city.md) | `bronze_public.city.city` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-022 |
| [public__city.country_id](../../target/silver/tables/public__city.md) | `bronze_public.city.country_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__country.country_id | CON-022, CON-052 |
| [public__city.last_update](../../target/silver/tables/public__city.md) | `bronze_public.city.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-022 |
| [public__country.country_id](../../target/silver/tables/public__country.md) | `bronze_public.country.country_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | unique, not_null | CON-023, CON-039 |
| [public__country.country](../../target/silver/tables/public__country.md) | `bronze_public.country.country` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-023 |
| [public__country.last_update](../../target/silver/tables/public__country.md) | `bronze_public.country.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-023 |
| [public__customer.customer_id](../../target/silver/tables/public__customer.md) | `bronze_public.customer.customer_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | unique, not_null | CON-024, CON-040 |
| [public__customer.store_id](../../target/silver/tables/public__customer.md) | `bronze_public.customer.store_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__store.store_id | CON-024, CON-054 |
| [public__customer.first_name](../../target/silver/tables/public__customer.md) | `bronze_public.customer.first_name` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-024 |
| [public__customer.last_name](../../target/silver/tables/public__customer.md) | `bronze_public.customer.last_name` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-024 |
| [public__customer.email](../../target/silver/tables/public__customer.md) | `bronze_public.customer.email` | pass-through | `varchar` (same) | — | kept as is | — |  |
| [public__customer.address_id](../../target/silver/tables/public__customer.md) | `bronze_public.customer.address_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__address.address_id | CON-024, CON-053 |
| [public__customer.activebool](../../target/silver/tables/public__customer.md) | `bronze_public.customer.activebool` | pass-through | `boolean` (same) | — | NULL fails the `not_null` test | not_null | CON-024 |
| [public__customer.create_date](../../target/silver/tables/public__customer.md) | `bronze_public.customer.create_date` | pass-through | `date` (same) | — | NULL fails the `not_null` test | not_null | CON-024 |
| [public__customer.last_update](../../target/silver/tables/public__customer.md) | `bronze_public.customer.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | kept as is | — |  |
| [public__customer.active](../../target/silver/tables/public__customer.md) | `bronze_public.customer.active` | pass-through | `integer` (same) | — | kept as is | — |  |
| [public__customer.uuid](../../target/silver/tables/public__customer.md) | `bronze_public.customer.uuid` | pass-through | `uuid` (same) | — | NULL fails the `not_null` test | not_null | CON-024 |
| [public__film.film_id](../../target/silver/tables/public__film.md) | `bronze_public.film.film_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | unique, not_null | CON-025, CON-041 |
| [public__film.title](../../target/silver/tables/public__film.md) | `bronze_public.film.title` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-025 |
| [public__film.description](../../target/silver/tables/public__film.md) | `bronze_public.film.description` | pass-through | `varchar` (same) | — | kept as is | — |  |
| [public__film.release_year](../../target/silver/tables/public__film.md) | `bronze_public.film.release_year` | pass-through | `integer` (same) | — | kept as is | — |  |
| [public__film.language_id](../../target/silver/tables/public__film.md) | `bronze_public.film.language_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__language.language_id | CON-025, CON-055 |
| [public__film.original_language_id](../../target/silver/tables/public__film.md) | `bronze_public.film.original_language_id` | pass-through | `integer` (same) | — | kept as is | relationships → public__language.language_id | CON-056 |
| [public__film.rental_duration](../../target/silver/tables/public__film.md) | `bronze_public.film.rental_duration` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null | CON-025 |
| [public__film.rental_rate](../../target/silver/tables/public__film.md) | `bronze_public.film.rental_rate` | pass-through | `decimal(4,2)` (same) | — | NULL fails the `not_null` test | not_null | CON-025 |
| [public__film.length](../../target/silver/tables/public__film.md) | `bronze_public.film.length` | pass-through | `integer` (same) | — | kept as is | — |  |
| [public__film.replacement_cost](../../target/silver/tables/public__film.md) | `bronze_public.film.replacement_cost` | pass-through | `decimal(5,2)` (same) | — | NULL fails the `not_null` test | not_null | CON-025 |
| [public__film.rating](../../target/silver/tables/public__film.md) | `bronze_public.film.rating` | pass-through | `varchar` (same) | — | kept as is | accepted_values ['G', 'PG', 'PG-13', 'R', 'NC-17'] | CON-057 |
| [public__film.last_update](../../target/silver/tables/public__film.md) | `bronze_public.film.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-025 |
| [public__film.special_features](../../target/silver/tables/public__film.md) | `bronze_public.film.special_features` | pass-through | `array(varchar)` (same) | — | kept as is | — |  |
| [public__film.fulltext](../../target/silver/tables/public__film.md) | `bronze_public.film.fulltext` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-025 |
| [public__film.length_hours](../../target/silver/tables/public__film.md) | `bronze_public.film.length_hours` | pass-through | `decimal(4,2)` (same) | — | kept as is | — |  |
| [public__film_actor.actor_id](../../target/silver/tables/public__film_actor.md) | `bronze_public.film_actor.actor_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__actor.actor_id | CON-026, CON-042, CON-058 |
| [public__film_actor.film_id](../../target/silver/tables/public__film_actor.md) | `bronze_public.film_actor.film_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__film.film_id | CON-026, CON-042, CON-059 |
| [public__film_actor.last_update](../../target/silver/tables/public__film_actor.md) | `bronze_public.film_actor.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-026 |
| [public__film_category.film_id](../../target/silver/tables/public__film_category.md) | `bronze_public.film_category.film_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__film.film_id | CON-027, CON-043, CON-061 |
| [public__film_category.category_id](../../target/silver/tables/public__film_category.md) | `bronze_public.film_category.category_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__category.category_id | CON-027, CON-043, CON-060 |
| [public__film_category.last_update](../../target/silver/tables/public__film_category.md) | `bronze_public.film_category.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-027 |
| [public__film_embedding.film_id](../../target/silver/tables/public__film_embedding.md) | `bronze_public.film_embedding.film_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | unique, not_null, relationships → public__film.film_id | CON-028, CON-044, CON-062 |
| [public__film_embedding.embedding](../../target/silver/tables/public__film_embedding.md) | `bronze_public.film_embedding.embedding` | pass-through | `array(real)` (same) | — | NULL fails the `not_null` test | not_null | CON-028 |
| [public__film_embedding.last_update](../../target/silver/tables/public__film_embedding.md) | `bronze_public.film_embedding.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-028 |
| [public__inventory.inventory_id](../../target/silver/tables/public__inventory.md) | `bronze_public.inventory.inventory_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | unique, not_null | CON-029, CON-045 |
| [public__inventory.film_id](../../target/silver/tables/public__inventory.md) | `bronze_public.inventory.film_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__film.film_id | CON-029, CON-063 |
| [public__inventory.store_id](../../target/silver/tables/public__inventory.md) | `bronze_public.inventory.store_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__store.store_id | CON-029, CON-064 |
| [public__inventory.last_update](../../target/silver/tables/public__inventory.md) | `bronze_public.inventory.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-029 |
| [public__language.language_id](../../target/silver/tables/public__language.md) | `bronze_public.language.language_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | unique, not_null | CON-030, CON-046 |
| [public__language.name](../../target/silver/tables/public__language.md) | `bronze_public.language.name` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-030 |
| [public__language.last_update](../../target/silver/tables/public__language.md) | `bronze_public.language.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-030 |
| [public__payment.payment_id](../../target/silver/tables/public__payment.md) | `bronze_public.payment.payment_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null | CON-031, CON-047 |
| [public__payment.customer_id](../../target/silver/tables/public__payment.md) | `bronze_public.payment.customer_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null | CON-031 |
| [public__payment.staff_id](../../target/silver/tables/public__payment.md) | `bronze_public.payment.staff_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null | CON-031 |
| [public__payment.rental_id](../../target/silver/tables/public__payment.md) | `bronze_public.payment.rental_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null | CON-031 |
| [public__payment.amount](../../target/silver/tables/public__payment.md) | `bronze_public.payment.amount` | pass-through | `decimal(5,2)` (same) | — | NULL fails the `not_null` test | not_null | CON-031 |
| [public__payment.payment_date](../../target/silver/tables/public__payment.md) | `bronze_public.payment.payment_date` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-031, CON-047 |
| [public__payment.uuid](../../target/silver/tables/public__payment.md) | `bronze_public.payment.uuid` | pass-through | `uuid` (same) | — | NULL fails the `not_null` test | not_null | CON-031 |
| [public__rental.rental_id](../../target/silver/tables/public__rental.md) | `bronze_public.rental.rental_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | unique, not_null | CON-032, CON-048 |
| [public__rental.rental_date](../../target/silver/tables/public__rental.md) | `bronze_public.rental.rental_date` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-032 |
| [public__rental.inventory_id](../../target/silver/tables/public__rental.md) | `bronze_public.rental.inventory_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__inventory.inventory_id | CON-032, CON-066 |
| [public__rental.customer_id](../../target/silver/tables/public__rental.md) | `bronze_public.rental.customer_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__customer.customer_id | CON-032, CON-065 |
| [public__rental.return_date](../../target/silver/tables/public__rental.md) | `bronze_public.rental.return_date` | pass-through | `timestamp(6) with time zone` (same) | — | kept as is | — |  |
| [public__rental.staff_id](../../target/silver/tables/public__rental.md) | `bronze_public.rental.staff_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__staff.staff_id | CON-032, CON-067 |
| [public__rental.last_update](../../target/silver/tables/public__rental.md) | `bronze_public.rental.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-032 |
| [public__rental.uuid](../../target/silver/tables/public__rental.md) | `bronze_public.rental.uuid` | pass-through | `uuid` (same) | — | NULL fails the `not_null` test | not_null | CON-032 |
| [public__staff.staff_id](../../target/silver/tables/public__staff.md) | `bronze_public.staff.staff_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | unique, not_null | CON-033, CON-049 |
| [public__staff.first_name](../../target/silver/tables/public__staff.md) | `bronze_public.staff.first_name` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-033 |
| [public__staff.last_name](../../target/silver/tables/public__staff.md) | `bronze_public.staff.last_name` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-033 |
| [public__staff.address_id](../../target/silver/tables/public__staff.md) | `bronze_public.staff.address_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__address.address_id | CON-033, CON-068 |
| [public__staff.email](../../target/silver/tables/public__staff.md) | `bronze_public.staff.email` | pass-through | `varchar` (same) | — | kept as is | — |  |
| [public__staff.store_id](../../target/silver/tables/public__staff.md) | `bronze_public.staff.store_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__store.store_id | CON-033, CON-069 |
| [public__staff.active](../../target/silver/tables/public__staff.md) | `bronze_public.staff.active` | pass-through | `boolean` (same) | — | NULL fails the `not_null` test | not_null | CON-033 |
| [public__staff.username](../../target/silver/tables/public__staff.md) | `bronze_public.staff.username` | pass-through | `varchar` (same) | — | NULL fails the `not_null` test | not_null | CON-033 |
| [public__staff.password](../../target/silver/tables/public__staff.md) | `bronze_public.staff.password` | pass-through | `varchar` (same) | — | kept as is | — |  |
| [public__staff.last_update](../../target/silver/tables/public__staff.md) | `bronze_public.staff.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-033 |
| [public__staff.picture](../../target/silver/tables/public__staff.md) | `bronze_public.staff.picture` | pass-through | `varbinary` (same) | — | kept as is | — |  |
| [public__store.store_id](../../target/silver/tables/public__store.md) | `bronze_public.store.store_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | unique, not_null | CON-034, CON-050 |
| [public__store.manager_staff_id](../../target/silver/tables/public__store.md) | `bronze_public.store.manager_staff_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null | CON-034 |
| [public__store.address_id](../../target/silver/tables/public__store.md) | `bronze_public.store.address_id` | pass-through | `integer` (same) | — | NULL fails the `not_null` test | not_null, relationships → public__address.address_id | CON-034, CON-070 |
| [public__store.last_update](../../target/silver/tables/public__store.md) | `bronze_public.store.last_update` | pass-through | `timestamp(6) with time zone` (same) | — | NULL fails the `not_null` test | not_null | CON-034 |
