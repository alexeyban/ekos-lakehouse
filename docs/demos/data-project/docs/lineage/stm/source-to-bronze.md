---
title: "Source-to-target mapping: source → bronze"
order: 52
ekos_generated: true
doc_id: PR-STM
purpose: "One row per target column - source, expression, type conversion, defaults, null handling, rules."
owner: "Data Engineer"
status: generated
version: 1.a0d89b
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Source-to-target mapping: source → bronze

Every bronze column from the deployed plan's mapping: expression, the PostgreSQL → Iceberg type and its lossiness. Rule ids: [requirements and constraints](../../business/requirements.md), [business rules](../../business/business-rules.md).

| Target column | Source column | Expression | Type (source → target) | Default | Null handling | DQ tests | Rules |
|---|---|---|---|---|---|---|---|
| `bronze_public.actor.actor_id` | [public.actor.actor_id](../../source/tables/public.actor.md) | pass-through | `integer` (same) | source default | NOT NULL in the source | — | CON-003 |
| `bronze_public.actor.first_name` | [public.actor.first_name](../../source/tables/public.actor.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-003 |
| `bronze_public.actor.last_name` | [public.actor.last_name](../../source/tables/public.actor.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-003 |
| `bronze_public.actor.last_update` | [public.actor.last_update](../../source/tables/public.actor.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-003 |
| `bronze_public.address.address_id` | [public.address.address_id](../../source/tables/public.address.md) | pass-through | `integer` (same) | source default | NOT NULL in the source | — | CON-004 |
| `bronze_public.address.address` | [public.address.address](../../source/tables/public.address.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-004 |
| `bronze_public.address.address2` | [public.address.address2](../../source/tables/public.address.md) | pass-through | `text` → `varchar` | — | nullable, kept as is | — | CON-004 |
| `bronze_public.address.district` | [public.address.district](../../source/tables/public.address.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-004 |
| `bronze_public.address.city_id` | [public.address.city_id](../../source/tables/public.address.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-004 |
| `bronze_public.address.postal_code` | [public.address.postal_code](../../source/tables/public.address.md) | pass-through | `text` → `varchar` | — | nullable, kept as is | — | CON-004 |
| `bronze_public.address.phone` | [public.address.phone](../../source/tables/public.address.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-004 |
| `bronze_public.address.last_update` | [public.address.last_update](../../source/tables/public.address.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-004 |
| `bronze_public.category.category_id` | [public.category.category_id](../../source/tables/public.category.md) | pass-through | `integer` (same) | source default | NOT NULL in the source | — | CON-005 |
| `bronze_public.category.name` | [public.category.name](../../source/tables/public.category.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-005 |
| `bronze_public.category.last_update` | [public.category.last_update](../../source/tables/public.category.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-005 |
| `bronze_public.city.city_id` | [public.city.city_id](../../source/tables/public.city.md) | pass-through | `integer` (same) | source default | NOT NULL in the source | — | CON-006 |
| `bronze_public.city.city` | [public.city.city](../../source/tables/public.city.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-006 |
| `bronze_public.city.country_id` | [public.city.country_id](../../source/tables/public.city.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-006 |
| `bronze_public.city.last_update` | [public.city.last_update](../../source/tables/public.city.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-006 |
| `bronze_public.country.country_id` | [public.country.country_id](../../source/tables/public.country.md) | pass-through | `integer` (same) | source default | NOT NULL in the source | — | CON-007 |
| `bronze_public.country.country` | [public.country.country](../../source/tables/public.country.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-007 |
| `bronze_public.country.last_update` | [public.country.last_update](../../source/tables/public.country.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-007 |
| `bronze_public.customer.customer_id` | [public.customer.customer_id](../../source/tables/public.customer.md) | pass-through | `integer` (same) | source default | NOT NULL in the source | — | CON-008 |
| `bronze_public.customer.store_id` | [public.customer.store_id](../../source/tables/public.customer.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-008 |
| `bronze_public.customer.first_name` | [public.customer.first_name](../../source/tables/public.customer.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-008 |
| `bronze_public.customer.last_name` | [public.customer.last_name](../../source/tables/public.customer.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-008 |
| `bronze_public.customer.email` | [public.customer.email](../../source/tables/public.customer.md) | pass-through | `text` → `varchar` | — | nullable, kept as is | — | CON-008 |
| `bronze_public.customer.address_id` | [public.customer.address_id](../../source/tables/public.customer.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-008 |
| `bronze_public.customer.activebool` | [public.customer.activebool](../../source/tables/public.customer.md) | pass-through | `boolean` (same) | source default | NOT NULL in the source | — | CON-008 |
| `bronze_public.customer.create_date` | [public.customer.create_date](../../source/tables/public.customer.md) | pass-through | `date` (same) | source default | NOT NULL in the source | — | CON-008 |
| `bronze_public.customer.last_update` | [public.customer.last_update](../../source/tables/public.customer.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | nullable, kept as is | — | CON-008 |
| `bronze_public.customer.active` | [public.customer.active](../../source/tables/public.customer.md) | pass-through | `integer` (same) | — | nullable, kept as is | — | CON-008 |
| `bronze_public.customer.uuid` | [public.customer.uuid](../../source/tables/public.customer.md) | pass-through | `uuid` (same) | source default | NOT NULL in the source | — | CON-008 |
| `bronze_public.film.film_id` | [public.film.film_id](../../source/tables/public.film.md) | pass-through | `integer` (same) | source default | NOT NULL in the source | — | CON-009 |
| `bronze_public.film.title` | [public.film.title](../../source/tables/public.film.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-009 |
| `bronze_public.film.description` | [public.film.description](../../source/tables/public.film.md) | pass-through | `text` → `varchar` | — | nullable, kept as is | — | CON-009 |
| `bronze_public.film.release_year` | [public.film.release_year](../../source/tables/public.film.md) | `CAST("release_year" AS integer)` | `year` → `integer` | — | nullable, kept as is | — | CON-009 |
| `bronze_public.film.language_id` | [public.film.language_id](../../source/tables/public.film.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-009 |
| `bronze_public.film.original_language_id` | [public.film.original_language_id](../../source/tables/public.film.md) | pass-through | `integer` (same) | — | nullable, kept as is | — | CON-009 |
| `bronze_public.film.rental_duration` | [public.film.rental_duration](../../source/tables/public.film.md) | `CAST("rental_duration" AS integer)` | `smallint` → `integer` [widening] | source default | NOT NULL in the source | — | CON-009 |
| `bronze_public.film.rental_rate` | [public.film.rental_rate](../../source/tables/public.film.md) | pass-through | `numeric(4,2)` → `decimal(4,2)` | source default | NOT NULL in the source | — | CON-009 |
| `bronze_public.film.length` | [public.film.length](../../source/tables/public.film.md) | `CAST("length" AS integer)` | `smallint` → `integer` [widening] | — | nullable, kept as is | — | CON-009 |
| `bronze_public.film.replacement_cost` | [public.film.replacement_cost](../../source/tables/public.film.md) | pass-through | `numeric(5,2)` → `decimal(5,2)` | source default | NOT NULL in the source | — | CON-009 |
| `bronze_public.film.rating` | [public.film.rating](../../source/tables/public.film.md) | pass-through | `mpaa_rating` → `varchar` | source default | nullable, kept as is | — | CON-009 |
| `bronze_public.film.last_update` | [public.film.last_update](../../source/tables/public.film.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-009 |
| `bronze_public.film.special_features` | [public.film.special_features](../../source/tables/public.film.md) | `CAST("special_features" AS array(varchar))` | `text[]` → `array(varchar)` | — | nullable, kept as is | — | CON-009 |
| `bronze_public.film.fulltext` | [public.film.fulltext](../../source/tables/public.film.md) | pass-through | `tsvector` → `varchar` [as_text] | — | NOT NULL in the source | — | CON-009 |
| `bronze_public.film.length_hours` | [public.film.length_hours](../../source/tables/public.film.md) | pass-through | `numeric(4,2)` → `decimal(4,2)` | source default | nullable, kept as is | — | CON-009 |
| `bronze_public.film_actor.actor_id` | [public.film_actor.actor_id](../../source/tables/public.film_actor.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-010 |
| `bronze_public.film_actor.film_id` | [public.film_actor.film_id](../../source/tables/public.film_actor.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-010 |
| `bronze_public.film_actor.last_update` | [public.film_actor.last_update](../../source/tables/public.film_actor.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-010 |
| `bronze_public.film_category.film_id` | [public.film_category.film_id](../../source/tables/public.film_category.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-011 |
| `bronze_public.film_category.category_id` | [public.film_category.category_id](../../source/tables/public.film_category.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-011 |
| `bronze_public.film_category.last_update` | [public.film_category.last_update](../../source/tables/public.film_category.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-011 |
| `bronze_public.film_embedding.film_id` | [public.film_embedding.film_id](../../source/tables/public.film_embedding.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-012 |
| `bronze_public.film_embedding.embedding` | [public.film_embedding.embedding](../../source/tables/public.film_embedding.md) | pass-through | `vector(20)` → `array(real)` | — | NOT NULL in the source | — | CON-012 |
| `bronze_public.film_embedding.last_update` | [public.film_embedding.last_update](../../source/tables/public.film_embedding.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-012 |
| `bronze_public.inventory.inventory_id` | [public.inventory.inventory_id](../../source/tables/public.inventory.md) | pass-through | `integer` (same) | source default | NOT NULL in the source | — | CON-013 |
| `bronze_public.inventory.film_id` | [public.inventory.film_id](../../source/tables/public.inventory.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-013 |
| `bronze_public.inventory.store_id` | [public.inventory.store_id](../../source/tables/public.inventory.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-013 |
| `bronze_public.inventory.last_update` | [public.inventory.last_update](../../source/tables/public.inventory.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-013 |
| `bronze_public.language.language_id` | [public.language.language_id](../../source/tables/public.language.md) | pass-through | `integer` (same) | source default | NOT NULL in the source | — | CON-014 |
| `bronze_public.language.name` | [public.language.name](../../source/tables/public.language.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-014 |
| `bronze_public.language.last_update` | [public.language.last_update](../../source/tables/public.language.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-014 |
| `bronze_public.payment.payment_id` | [public.payment.payment_id](../../source/tables/public.payment.md) | pass-through | `integer` (same) | source default | NOT NULL in the source | — | CON-015 |
| `bronze_public.payment.customer_id` | [public.payment.customer_id](../../source/tables/public.payment.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-015 |
| `bronze_public.payment.staff_id` | [public.payment.staff_id](../../source/tables/public.payment.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-015 |
| `bronze_public.payment.rental_id` | [public.payment.rental_id](../../source/tables/public.payment.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-015 |
| `bronze_public.payment.amount` | [public.payment.amount](../../source/tables/public.payment.md) | pass-through | `numeric(5,2)` → `decimal(5,2)` | — | NOT NULL in the source | — | CON-015 |
| `bronze_public.payment.payment_date` | [public.payment.payment_date](../../source/tables/public.payment.md) | `CAST("payment_date" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | — | NOT NULL in the source | — | CON-015 |
| `bronze_public.payment.uuid` | [public.payment.uuid](../../source/tables/public.payment.md) | pass-through | `uuid` (same) | source default | NOT NULL in the source | — | CON-015 |
| `bronze_public.rental.rental_id` | [public.rental.rental_id](../../source/tables/public.rental.md) | pass-through | `integer` (same) | source default | NOT NULL in the source | — | CON-016 |
| `bronze_public.rental.rental_date` | [public.rental.rental_date](../../source/tables/public.rental.md) | `CAST("rental_date" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | — | NOT NULL in the source | — | CON-016 |
| `bronze_public.rental.inventory_id` | [public.rental.inventory_id](../../source/tables/public.rental.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-016 |
| `bronze_public.rental.customer_id` | [public.rental.customer_id](../../source/tables/public.rental.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-016 |
| `bronze_public.rental.return_date` | [public.rental.return_date](../../source/tables/public.rental.md) | `CAST("return_date" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | — | nullable, kept as is | — | CON-016 |
| `bronze_public.rental.staff_id` | [public.rental.staff_id](../../source/tables/public.rental.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-016 |
| `bronze_public.rental.last_update` | [public.rental.last_update](../../source/tables/public.rental.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-016 |
| `bronze_public.rental.uuid` | [public.rental.uuid](../../source/tables/public.rental.md) | pass-through | `uuid` (same) | source default | NOT NULL in the source | — | CON-016 |
| `bronze_public.staff.staff_id` | [public.staff.staff_id](../../source/tables/public.staff.md) | pass-through | `integer` (same) | source default | NOT NULL in the source | — | CON-017 |
| `bronze_public.staff.first_name` | [public.staff.first_name](../../source/tables/public.staff.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-017 |
| `bronze_public.staff.last_name` | [public.staff.last_name](../../source/tables/public.staff.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-017 |
| `bronze_public.staff.address_id` | [public.staff.address_id](../../source/tables/public.staff.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-017 |
| `bronze_public.staff.email` | [public.staff.email](../../source/tables/public.staff.md) | pass-through | `text` → `varchar` | — | nullable, kept as is | — | CON-017 |
| `bronze_public.staff.store_id` | [public.staff.store_id](../../source/tables/public.staff.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-017 |
| `bronze_public.staff.active` | [public.staff.active](../../source/tables/public.staff.md) | pass-through | `boolean` (same) | source default | NOT NULL in the source | — | CON-017 |
| `bronze_public.staff.username` | [public.staff.username](../../source/tables/public.staff.md) | pass-through | `text` → `varchar` | — | NOT NULL in the source | — | CON-017 |
| `bronze_public.staff.password` | [public.staff.password](../../source/tables/public.staff.md) | pass-through | `text` → `varchar` | — | nullable, kept as is | — | CON-017 |
| `bronze_public.staff.last_update` | [public.staff.last_update](../../source/tables/public.staff.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-017 |
| `bronze_public.staff.picture` | [public.staff.picture](../../source/tables/public.staff.md) | pass-through | `bytea` → `varbinary` | — | nullable, kept as is | — | CON-017 |
| `bronze_public.store.store_id` | [public.store.store_id](../../source/tables/public.store.md) | pass-through | `integer` (same) | source default | NOT NULL in the source | — | CON-018 |
| `bronze_public.store.manager_staff_id` | [public.store.manager_staff_id](../../source/tables/public.store.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-018 |
| `bronze_public.store.address_id` | [public.store.address_id](../../source/tables/public.store.md) | pass-through | `integer` (same) | — | NOT NULL in the source | — | CON-018 |
| `bronze_public.store.last_update` | [public.store.last_update](../../source/tables/public.store.md) | `CAST("last_update" AS timestamp(6) with time zone)` | `timestamp with time zone` → `timestamp(6) with time zone` | source default | NOT NULL in the source | — | CON-018 |
