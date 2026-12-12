---
title: "Data dictionary"
order: 71
ekos_generated: true
doc_id: DM-TGT-DICT
purpose: "Every target column with its meaning, allowed values, source mapping and classification."
owner: "Data Steward"
status: generated
version: 2.17a488
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Data dictionary

Business-facing columns: silver (conformed entities) and gold (marts). Descriptions come from source comments and mart definitions; allowed values from `accepted_values` tests and the source's enum labels; the transformation is the column's lineage step by step. No value is read from a table.

## [gold__rentals_by_customer_month](../target/gold/marts/rentals_by_customer_month.md) (gold)

| Column | Logical type | Description | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|
| `customer` | number | customer.customer_id — column `customer.customer_id` | public.customer.customer_id | `"customer"."customer_id"` |  | Internal |
| `customer_email` | text | customer.email — column `customer.email` | public.customer.email | `"customer"."email"` | email ⚠️ unmasked | Confidential |
| `month` | timestamp | month of rental.rental_date — `rental.rental_date` truncated to the month | public.rental.rental_date | `DATE_TRUNC('MONTH', "rental"."rental_date")` |  | Internal |
| `rentals` | number | count of rental.rental_id — count over `rental.rental_id` | public.rental.rental_id | `COUNT("rental"."rental_id")` |  | Internal |

## [gold__revenue_by_customer_month](../target/gold/marts/revenue_by_customer_month.md) (gold)

| Column | Logical type | Description | Source | Transformation | Class |
|---|---|---|---|---|---|
| `customer` | number | payment.customer_id — column `payment.customer_id` | public.payment.customer_id | `"payment"."customer_id"` | Internal |
| `month` | timestamp | month of payment.payment_date — `payment.payment_date` truncated to the month | public.payment.payment_date | `DATE_TRUNC('MONTH', "payment"."payment_date")` | Internal |
| `payments` | number | count of payment.payment_id — count over `payment.payment_id` | public.payment.payment_id | `COUNT("payment"."payment_id")` | Internal |
| `revenue` | amount | sum of payment.amount — sum over `payment.amount` | public.payment.amount | `SUM("payment"."amount")` | Internal |

## [public__actor](../target/silver/tables/public__actor.md) (silver)

| Column | Type | Logical type | Nullability | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|
| `actor_id` | `integer` | identifier | required | public.actor.actor_id | pass-through |  | Internal |
| `first_name` | `varchar` | text | required | public.actor.first_name | pass-through | personname ⚠️ unmasked | Confidential |
| `last_name` | `varchar` | text | required | public.actor.last_name | pass-through | personname ⚠️ unmasked | Confidential |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.actor.last_update | pass-through |  | Internal |

## [public__address](../target/silver/tables/public__address.md) (silver)

Transformation: pass-through (all 8 rows).

| Column | Type | Logical type | Nullability | Source | PII | Class |
|---|---|---|---|---|---|---|
| `address_id` | `integer` | identifier | required | public.address.address_id | postaladdress ⚠️ unmasked | Confidential |
| `address` | `varchar` | text | required | public.address.address | postaladdress ⚠️ unmasked | Confidential |
| `address2` | `varchar` | text |  | public.address.address2 | postaladdress ⚠️ unmasked | Confidential |
| `district` | `varchar` | text | required | public.address.district |  | Internal |
| `city_id` | `integer` | identifier | required | public.address.city_id |  | Internal |
| `postal_code` | `varchar` | text |  | public.address.postal_code | postaladdress ⚠️ unmasked | Confidential |
| `phone` | `varchar` | text | required | public.address.phone | phone ⚠️ unmasked | Confidential |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.address.last_update |  | Internal |

## [public__category](../target/silver/tables/public__category.md) (silver)

| Column | Type | Logical type | Nullability | Source | Transformation | Class |
|---|---|---|---|---|---|---|
| `category_id` | `integer` | identifier | required | public.category.category_id | pass-through | Internal |
| `name` | `varchar` | text | required | public.category.name | pass-through | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.category.last_update | pass-through | Internal |

## [public__city](../target/silver/tables/public__city.md) (silver)

| Column | Type | Logical type | Nullability | Source | Transformation | Class |
|---|---|---|---|---|---|---|
| `city_id` | `integer` | identifier | required | public.city.city_id | pass-through | Internal |
| `city` | `varchar` | text | required | public.city.city | pass-through | Internal |
| `country_id` | `integer` | identifier | required | public.city.country_id | pass-through | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.city.last_update | pass-through | Internal |

## [public__country](../target/silver/tables/public__country.md) (silver)

| Column | Type | Logical type | Nullability | Source | Transformation | Class |
|---|---|---|---|---|---|---|
| `country_id` | `integer` | identifier | required | public.country.country_id | pass-through | Internal |
| `country` | `varchar` | text | required | public.country.country | pass-through | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.country.last_update | pass-through | Internal |

## [public__customer](../target/silver/tables/public__customer.md) (silver)

Transformation: pass-through (all 11 rows).

| Column | Type | Logical type | Nullability | Source | PII | Class |
|---|---|---|---|---|---|---|
| `customer_id` | `integer` | identifier | required | public.customer.customer_id |  | Internal |
| `store_id` | `integer` | identifier | required | public.customer.store_id |  | Internal |
| `first_name` | `varchar` | text | required | public.customer.first_name | personname ⚠️ unmasked | Confidential |
| `last_name` | `varchar` | text | required | public.customer.last_name | personname ⚠️ unmasked | Confidential |
| `email` | `varchar` | text |  | public.customer.email | email ⚠️ unmasked | Confidential |
| `address_id` | `integer` | identifier | required | public.customer.address_id | postaladdress ⚠️ unmasked | Confidential |
| `activebool` | `boolean` | flag | required | public.customer.activebool |  | Internal |
| `create_date` | `date` | date | required | public.customer.create_date |  | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp |  | public.customer.last_update |  | Internal |
| `active` | `integer` | number |  | public.customer.active |  | Internal |
| `uuid` | `uuid` | other | required | public.customer.uuid |  | Internal |

## [public__film](../target/silver/tables/public__film.md) (silver)

Transformation: pass-through (all 15 rows).

Class: Internal (all 15 rows).

| Column | Type | Logical type | Nullability | Source |
|---|---|---|---|---|
| `film_id` | `integer` | identifier | required | public.film.film_id |
| `title` | `varchar` | text | required | public.film.title |
| `description` | `varchar` | text |  | public.film.description |
| `release_year` | `integer` | number |  | public.film.release_year |
| `language_id` | `integer` | identifier | required | public.film.language_id |
| `original_language_id` | `integer` | identifier |  | public.film.original_language_id |
| `rental_duration` | `integer` | number | required | public.film.rental_duration |
| `rental_rate` | `decimal(4,2)` | number | required | public.film.rental_rate |
| `length` | `integer` | number |  | public.film.length |
| `replacement_cost` | `decimal(5,2)` | amount | required | public.film.replacement_cost |
| `rating` | `varchar` | code |  | public.film.rating |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.film.last_update |
| `special_features` | `array(varchar)` | text |  | public.film.special_features |
| `fulltext` | `varchar` | text | required | public.film.fulltext |
| `length_hours` | `decimal(4,2)` | number |  | public.film.length_hours |

Allowed values is given for 1 of 15 rows only: `rating` (`G`, `PG`, `PG-13`, `R`, `NC-17` (label unknown)).

## [public__film_actor](../target/silver/tables/public__film_actor.md) (silver)

| Column | Type | Logical type | Nullability | Source | Transformation | Class |
|---|---|---|---|---|---|---|
| `actor_id` | `integer` | identifier | required | public.film_actor.actor_id | pass-through | Internal |
| `film_id` | `integer` | identifier | required | public.film_actor.film_id | pass-through | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.film_actor.last_update | pass-through | Internal |

## [public__film_category](../target/silver/tables/public__film_category.md) (silver)

| Column | Type | Logical type | Nullability | Source | Transformation | Class |
|---|---|---|---|---|---|---|
| `film_id` | `integer` | identifier | required | public.film_category.film_id | pass-through | Internal |
| `category_id` | `integer` | identifier | required | public.film_category.category_id | pass-through | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.film_category.last_update | pass-through | Internal |

## [public__film_embedding](../target/silver/tables/public__film_embedding.md) (silver)

| Column | Type | Logical type | Nullability | Source | Transformation | Class |
|---|---|---|---|---|---|---|
| `film_id` | `integer` | identifier | required | public.film_embedding.film_id | pass-through | Internal |
| `embedding` | `array(real)` | number | required | public.film_embedding.embedding | pass-through | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.film_embedding.last_update | pass-through | Internal |

## [public__inventory](../target/silver/tables/public__inventory.md) (silver)

| Column | Type | Logical type | Nullability | Source | Transformation | Class |
|---|---|---|---|---|---|---|
| `inventory_id` | `integer` | identifier | required | public.inventory.inventory_id | pass-through | Internal |
| `film_id` | `integer` | identifier | required | public.inventory.film_id | pass-through | Internal |
| `store_id` | `integer` | identifier | required | public.inventory.store_id | pass-through | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.inventory.last_update | pass-through | Internal |

## [public__language](../target/silver/tables/public__language.md) (silver)

| Column | Type | Logical type | Nullability | Source | Transformation | Class |
|---|---|---|---|---|---|---|
| `language_id` | `integer` | identifier | required | public.language.language_id | pass-through | Internal |
| `name` | `varchar` | text | required | public.language.name | pass-through | Internal |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.language.last_update | pass-through | Internal |

## [public__payment](../target/silver/tables/public__payment.md) (silver)

Nullability: required (all 7 rows).

Transformation: pass-through (all 7 rows).

Class: Internal (all 7 rows).

| Column | Type | Logical type | Source |
|---|---|---|---|
| `payment_id` | `integer` | identifier | public.payment.payment_id |
| `customer_id` | `integer` | identifier | public.payment.customer_id |
| `staff_id` | `integer` | identifier | public.payment.staff_id |
| `rental_id` | `integer` | identifier | public.payment.rental_id |
| `amount` | `decimal(5,2)` | amount | public.payment.amount |
| `payment_date` | `timestamp(6) with time zone` | timestamp | public.payment.payment_date |
| `uuid` | `uuid` | other | public.payment.uuid |

## [public__rental](../target/silver/tables/public__rental.md) (silver)

Transformation: pass-through (all 8 rows).

Class: Internal (all 8 rows).

| Column | Type | Logical type | Nullability | Source |
|---|---|---|---|---|
| `rental_id` | `integer` | identifier | required | public.rental.rental_id |
| `rental_date` | `timestamp(6) with time zone` | timestamp | required | public.rental.rental_date |
| `inventory_id` | `integer` | identifier | required | public.rental.inventory_id |
| `customer_id` | `integer` | identifier | required | public.rental.customer_id |
| `return_date` | `timestamp(6) with time zone` | timestamp |  | public.rental.return_date |
| `staff_id` | `integer` | identifier | required | public.rental.staff_id |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.rental.last_update |
| `uuid` | `uuid` | other | required | public.rental.uuid |

## [public__staff](../target/silver/tables/public__staff.md) (silver)

Transformation: pass-through (all 11 rows).

| Column | Type | Logical type | Nullability | Source | PII | Class |
|---|---|---|---|---|---|---|
| `staff_id` | `integer` | identifier | required | public.staff.staff_id |  | Internal |
| `first_name` | `varchar` | text | required | public.staff.first_name | personname ⚠️ unmasked | Confidential |
| `last_name` | `varchar` | text | required | public.staff.last_name | personname ⚠️ unmasked | Confidential |
| `address_id` | `integer` | identifier | required | public.staff.address_id | postaladdress ⚠️ unmasked | Confidential |
| `email` | `varchar` | text |  | public.staff.email | email ⚠️ unmasked | Confidential |
| `store_id` | `integer` | identifier | required | public.staff.store_id |  | Internal |
| `active` | `boolean` | flag | required | public.staff.active |  | Internal |
| `username` | `varchar` | text | required | public.staff.username |  | Internal |
| `password` | `varchar` | text |  | public.staff.password | credential ⚠️ unmasked | Confidential |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.staff.last_update |  | Internal |
| `picture` | `varbinary` | other |  | public.staff.picture |  | Internal |

## [public__store](../target/silver/tables/public__store.md) (silver)

| Column | Type | Logical type | Nullability | Source | Transformation | PII | Class |
|---|---|---|---|---|---|---|---|
| `store_id` | `integer` | identifier | required | public.store.store_id | pass-through |  | Internal |
| `manager_staff_id` | `integer` | identifier | required | public.store.manager_staff_id | pass-through |  | Internal |
| `address_id` | `integer` | identifier | required | public.store.address_id | pass-through | postaladdress ⚠️ unmasked | Confidential |
| `last_update` | `timestamp(6) with time zone` | timestamp | required | public.store.last_update | pass-through |  | Internal |
