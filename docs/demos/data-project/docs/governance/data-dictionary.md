---
title: "Data dictionary"
order: 71
ekos_generated: true
doc_id: DM-TGT-DICT
purpose: "Every target column with its meaning, allowed values, source mapping and classification."
owner: "Data Steward"
status: generated
version: 1.0f4864
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Data dictionary

Business-facing columns: silver (conformed entities) and gold (marts). Descriptions come from source comments and mart definitions; allowed values from `accepted_values` tests and the source's enum labels; the transformation is the column's lineage step by step. No value is read from a table.

## [gold__rentals_by_customer_month](../target/gold/marts/rentals_by_customer_month.md) (gold)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `customer` |  | number | customer.customer_id — column `customer.customer_id` |  |  | public.customer.customer_id | `"customer"."customer_id"` |  | Internal |
| `customer_email` |  | text | customer.email — column `customer.email` |  |  | public.customer.email | `"customer"."email"` | email ⚠️ unmasked | Confidential |
| `month` |  | timestamp | month of rental.rental_date — `rental.rental_date` truncated to the month |  |  | public.rental.rental_date | `DATE_TRUNC('MONTH', "rental"."rental_date")` |  | Internal |
| `rentals` |  | number | count of rental.rental_id — count over `rental.rental_id` |  |  | public.rental.rental_id | `COUNT("rental"."rental_id")` |  | Internal |

## [gold__revenue_by_customer_month](../target/gold/marts/revenue_by_customer_month.md) (gold)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `customer` |  | number | payment.customer_id — column `payment.customer_id` |  |  | public.payment.customer_id | `"payment"."customer_id"` |  | Internal |
| `month` |  | timestamp | month of payment.payment_date — `payment.payment_date` truncated to the month |  |  | public.payment.payment_date | `DATE_TRUNC('MONTH', "payment"."payment_date")` |  | Internal |
| `payments` |  | number | count of payment.payment_id — count over `payment.payment_id` |  |  | public.payment.payment_id | `COUNT("payment"."payment_id")` |  | Internal |
| `revenue` |  | amount | sum of payment.amount — sum over `payment.amount` |  |  | public.payment.amount | `SUM("payment"."amount")` |  | Internal |

## [public__actor](../target/silver/tables/public__actor.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `actor_id` | `integer` | identifier |  | required |  | public.actor.actor_id | pass-through |  | Internal |
| `first_name` | `varchar` | text |  | required |  | public.actor.first_name | pass-through | personname ⚠️ unmasked | Confidential |
| `last_name` | `varchar` | text |  | required |  | public.actor.last_name | pass-through | personname ⚠️ unmasked | Confidential |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.actor.last_update | pass-through |  | Internal |

## [public__address](../target/silver/tables/public__address.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `address_id` | `integer` | identifier |  | required |  | public.address.address_id | pass-through | postaladdress ⚠️ unmasked | Confidential |
| `address` | `varchar` | text |  | required |  | public.address.address | pass-through | postaladdress ⚠️ unmasked | Confidential |
| `address2` | `varchar` | text |  |  |  | public.address.address2 | pass-through | postaladdress ⚠️ unmasked | Confidential |
| `district` | `varchar` | text |  | required |  | public.address.district | pass-through |  | Internal |
| `city_id` | `integer` | identifier |  | required |  | public.address.city_id | pass-through |  | Internal |
| `postal_code` | `varchar` | text |  |  |  | public.address.postal_code | pass-through | postaladdress ⚠️ unmasked | Confidential |
| `phone` | `varchar` | text |  | required |  | public.address.phone | pass-through | phone ⚠️ unmasked | Confidential |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.address.last_update | pass-through |  | Internal |

## [public__category](../target/silver/tables/public__category.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `category_id` | `integer` | identifier |  | required |  | public.category.category_id | pass-through |  | Internal |
| `name` | `varchar` | text |  | required |  | public.category.name | pass-through |  | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.category.last_update | pass-through |  | Internal |

## [public__city](../target/silver/tables/public__city.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `city_id` | `integer` | identifier |  | required |  | public.city.city_id | pass-through |  | Internal |
| `city` | `varchar` | text |  | required |  | public.city.city | pass-through |  | Internal |
| `country_id` | `integer` | identifier |  | required |  | public.city.country_id | pass-through |  | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.city.last_update | pass-through |  | Internal |

## [public__country](../target/silver/tables/public__country.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `country_id` | `integer` | identifier |  | required |  | public.country.country_id | pass-through |  | Internal |
| `country` | `varchar` | text |  | required |  | public.country.country | pass-through |  | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.country.last_update | pass-through |  | Internal |

## [public__customer](../target/silver/tables/public__customer.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `customer_id` | `integer` | identifier |  | required |  | public.customer.customer_id | pass-through |  | Internal |
| `store_id` | `integer` | identifier |  | required |  | public.customer.store_id | pass-through |  | Internal |
| `first_name` | `varchar` | text |  | required |  | public.customer.first_name | pass-through | personname ⚠️ unmasked | Confidential |
| `last_name` | `varchar` | text |  | required |  | public.customer.last_name | pass-through | personname ⚠️ unmasked | Confidential |
| `email` | `varchar` | text |  |  |  | public.customer.email | pass-through | email ⚠️ unmasked | Confidential |
| `address_id` | `integer` | identifier |  | required |  | public.customer.address_id | pass-through | postaladdress ⚠️ unmasked | Confidential |
| `activebool` | `boolean` | flag |  | required |  | public.customer.activebool | pass-through |  | Internal |
| `create_date` | `date` | date |  | required |  | public.customer.create_date | pass-through |  | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp |  |  |  | public.customer.last_update | pass-through |  | Internal |
| `active` | `integer` | number |  |  |  | public.customer.active | pass-through |  | Internal |
| `uuid` | `uuid` | other |  | required |  | public.customer.uuid | pass-through |  | Internal |

## [public__film](../target/silver/tables/public__film.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `film_id` | `integer` | identifier |  | required |  | public.film.film_id | pass-through |  | Internal |
| `title` | `varchar` | text |  | required |  | public.film.title | pass-through |  | Internal |
| `description` | `varchar` | text |  |  |  | public.film.description | pass-through |  | Internal |
| `release_year` | `integer` | number |  |  |  | public.film.release_year | pass-through |  | Internal |
| `language_id` | `integer` | identifier |  | required |  | public.film.language_id | pass-through |  | Internal |
| `original_language_id` | `integer` | identifier |  |  |  | public.film.original_language_id | pass-through |  | Internal |
| `rental_duration` | `integer` | number |  | required |  | public.film.rental_duration | pass-through |  | Internal |
| `rental_rate` | `decimal(4,2)` | number |  | required |  | public.film.rental_rate | pass-through |  | Internal |
| `length` | `integer` | number |  |  |  | public.film.length | pass-through |  | Internal |
| `replacement_cost` | `decimal(5,2)` | amount |  | required |  | public.film.replacement_cost | pass-through |  | Internal |
| `rating` | `varchar` | code |  |  | `G`, `PG`, `PG-13`, `R`, `NC-17` | public.film.rating | pass-through |  | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.film.last_update | pass-through |  | Internal |
| `special_features` | `array(varchar)` | text |  |  |  | public.film.special_features | pass-through |  | Internal |
| `fulltext` | `varchar` | text |  | required |  | public.film.fulltext | pass-through |  | Internal |
| `length_hours` | `decimal(4,2)` | number |  |  |  | public.film.length_hours | pass-through |  | Internal |

## [public__film_actor](../target/silver/tables/public__film_actor.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `actor_id` | `integer` | identifier |  | required |  | public.film_actor.actor_id | pass-through |  | Internal |
| `film_id` | `integer` | identifier |  | required |  | public.film_actor.film_id | pass-through |  | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.film_actor.last_update | pass-through |  | Internal |

## [public__film_category](../target/silver/tables/public__film_category.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `film_id` | `integer` | identifier |  | required |  | public.film_category.film_id | pass-through |  | Internal |
| `category_id` | `integer` | identifier |  | required |  | public.film_category.category_id | pass-through |  | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.film_category.last_update | pass-through |  | Internal |

## [public__film_embedding](../target/silver/tables/public__film_embedding.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `film_id` | `integer` | identifier |  | required |  | public.film_embedding.film_id | pass-through |  | Internal |
| `embedding` | `array(real)` | number |  | required |  | public.film_embedding.embedding | pass-through |  | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.film_embedding.last_update | pass-through |  | Internal |

## [public__inventory](../target/silver/tables/public__inventory.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `inventory_id` | `integer` | identifier |  | required |  | public.inventory.inventory_id | pass-through |  | Internal |
| `film_id` | `integer` | identifier |  | required |  | public.inventory.film_id | pass-through |  | Internal |
| `store_id` | `integer` | identifier |  | required |  | public.inventory.store_id | pass-through |  | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.inventory.last_update | pass-through |  | Internal |

## [public__language](../target/silver/tables/public__language.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `language_id` | `integer` | identifier |  | required |  | public.language.language_id | pass-through |  | Internal |
| `name` | `varchar` | text |  | required |  | public.language.name | pass-through |  | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.language.last_update | pass-through |  | Internal |

## [public__payment](../target/silver/tables/public__payment.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `payment_id` | `integer` | identifier |  | required |  | public.payment.payment_id | pass-through |  | Internal |
| `customer_id` | `integer` | identifier |  | required |  | public.payment.customer_id | pass-through |  | Internal |
| `staff_id` | `integer` | identifier |  | required |  | public.payment.staff_id | pass-through |  | Internal |
| `rental_id` | `integer` | identifier |  | required |  | public.payment.rental_id | pass-through |  | Internal |
| `amount` | `decimal(5,2)` | amount |  | required |  | public.payment.amount | pass-through |  | Internal |
| `payment_date` | `timestamp(6) with time zone` | timestamp |  | required |  | public.payment.payment_date | pass-through |  | Internal |
| `uuid` | `uuid` | other |  | required |  | public.payment.uuid | pass-through |  | Internal |

## [public__rental](../target/silver/tables/public__rental.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `rental_id` | `integer` | identifier |  | required |  | public.rental.rental_id | pass-through |  | Internal |
| `rental_date` | `timestamp(6) with time zone` | timestamp |  | required |  | public.rental.rental_date | pass-through |  | Internal |
| `inventory_id` | `integer` | identifier |  | required |  | public.rental.inventory_id | pass-through |  | Internal |
| `customer_id` | `integer` | identifier |  | required |  | public.rental.customer_id | pass-through |  | Internal |
| `return_date` | `timestamp(6) with time zone` | timestamp |  |  |  | public.rental.return_date | pass-through |  | Internal |
| `staff_id` | `integer` | identifier |  | required |  | public.rental.staff_id | pass-through |  | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.rental.last_update | pass-through |  | Internal |
| `uuid` | `uuid` | other |  | required |  | public.rental.uuid | pass-through |  | Internal |

## [public__staff](../target/silver/tables/public__staff.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `staff_id` | `integer` | identifier |  | required |  | public.staff.staff_id | pass-through |  | Internal |
| `first_name` | `varchar` | text |  | required |  | public.staff.first_name | pass-through | personname ⚠️ unmasked | Confidential |
| `last_name` | `varchar` | text |  | required |  | public.staff.last_name | pass-through | personname ⚠️ unmasked | Confidential |
| `address_id` | `integer` | identifier |  | required |  | public.staff.address_id | pass-through | postaladdress ⚠️ unmasked | Confidential |
| `email` | `varchar` | text |  |  |  | public.staff.email | pass-through | email ⚠️ unmasked | Confidential |
| `store_id` | `integer` | identifier |  | required |  | public.staff.store_id | pass-through |  | Internal |
| `active` | `boolean` | flag |  | required |  | public.staff.active | pass-through |  | Internal |
| `username` | `varchar` | text |  | required |  | public.staff.username | pass-through |  | Internal |
| `password` | `varchar` | text |  |  |  | public.staff.password | pass-through | credential ⚠️ unmasked | Confidential |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.staff.last_update | pass-through |  | Internal |
| `picture` | `varbinary` | other |  |  |  | public.staff.picture | pass-through |  | Internal |

## [public__store](../target/silver/tables/public__store.md) (silver)

| Column | Type | Logical type | Description | Nullability | Allowed values | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|---|---|
| `store_id` | `integer` | identifier |  | required |  | public.store.store_id | pass-through |  | Internal |
| `manager_staff_id` | `integer` | identifier |  | required |  | public.store.manager_staff_id | pass-through |  | Internal |
| `address_id` | `integer` | identifier |  | required |  | public.store.address_id | pass-through | postaladdress ⚠️ unmasked | Confidential |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | required |  | public.store.last_update | pass-through |  | Internal |
