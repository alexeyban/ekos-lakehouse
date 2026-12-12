---
title: "Data dictionary — OTHER"
order: 1
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-DICT
purpose: "Every source column with its business name, meaning and allowed values."
owner: "Data Steward"
status: generated
version: 1.5ff01e
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Data dictionary — OTHER

Every column of area **OTHER**. Allowed values come from code lists, the application model's yes/no columns, check constraints and references; no value is ever read from a row.

| table | column | type | nullable | logical type | business name | description | allowed values |
|---|---|---|---|---|---|---|---|
| [ACTOR](../../source/data-model/other/actor.md) | `actor_id` | integer | no | identifier |  |  |  |
| [ACTOR](../../source/data-model/other/actor.md) | `first_name` | text | no | text |  |  |  |
| [ACTOR](../../source/data-model/other/actor.md) | `last_name` | text | no | text |  |  |  |
| [ACTOR](../../source/data-model/other/actor.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
| [ADDRESS](../../source/data-model/other/address.md) | `address_id` | integer | no | identifier |  |  |  |
| [ADDRESS](../../source/data-model/other/address.md) | `address` | text | no | text |  |  |  |
| [ADDRESS](../../source/data-model/other/address.md) | `address2` | text | yes | text |  |  |  |
| [ADDRESS](../../source/data-model/other/address.md) | `district` | text | no | text |  |  |  |
| [ADDRESS](../../source/data-model/other/address.md) | `city_id` | integer | no | identifier |  |  | → [CITY](../../source/data-model/other/city.md) |
| [ADDRESS](../../source/data-model/other/address.md) | `postal_code` | text | yes | text |  |  |  |
| [ADDRESS](../../source/data-model/other/address.md) | `phone` | text | no | text |  |  |  |
| [ADDRESS](../../source/data-model/other/address.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
| [CATEGORY](../../source/data-model/other/category.md) | `category_id` | integer | no | identifier |  |  |  |
| [CATEGORY](../../source/data-model/other/category.md) | `name` | text | no | text |  |  |  |
| [CATEGORY](../../source/data-model/other/category.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
| [CITY](../../source/data-model/other/city.md) | `city_id` | integer | no | identifier |  |  |  |
| [CITY](../../source/data-model/other/city.md) | `city` | text | no | text |  |  |  |
| [CITY](../../source/data-model/other/city.md) | `country_id` | integer | no | identifier |  |  | → [COUNTRY](../../source/data-model/other/country.md) |
| [CITY](../../source/data-model/other/city.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
| [COUNTRY](../../source/data-model/other/country.md) | `country_id` | integer | no | identifier |  |  |  |
| [COUNTRY](../../source/data-model/other/country.md) | `country` | text | no | text |  |  |  |
| [COUNTRY](../../source/data-model/other/country.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
| [CUSTOMER](../../source/data-model/other/customer.md) | `customer_id` | integer | no | identifier |  |  |  |
| [CUSTOMER](../../source/data-model/other/customer.md) | `store_id` | integer | no | identifier |  |  | → [STORE](../../source/data-model/other/store.md) |
| [CUSTOMER](../../source/data-model/other/customer.md) | `first_name` | text | no | text |  |  |  |
| [CUSTOMER](../../source/data-model/other/customer.md) | `last_name` | text | no | text |  |  |  |
| [CUSTOMER](../../source/data-model/other/customer.md) | `email` | text | yes | text |  |  |  |
| [CUSTOMER](../../source/data-model/other/customer.md) | `address_id` | integer | no | identifier |  |  | → [ADDRESS](../../source/data-model/other/address.md) |
| [CUSTOMER](../../source/data-model/other/customer.md) | `activebool` | boolean | no | other |  |  |  |
| [CUSTOMER](../../source/data-model/other/customer.md) | `create_date` | date | no | date |  |  |  |
| [CUSTOMER](../../source/data-model/other/customer.md) | `last_update` | timestamp with time zone | yes | timestamp |  |  |  |
| [CUSTOMER](../../source/data-model/other/customer.md) | `active` | integer | yes | number |  |  |  |
| [CUSTOMER](../../source/data-model/other/customer.md) | `uuid` | uuid | no | other |  |  |  |
| [FILM](../../source/data-model/other/film.md) | `film_id` | integer | no | identifier |  |  |  |
| [FILM](../../source/data-model/other/film.md) | `title` | text | no | text |  |  |  |
| [FILM](../../source/data-model/other/film.md) | `description` | text | yes | text |  |  |  |
| [FILM](../../source/data-model/other/film.md) | `release_year` | year | yes | other |  |  |  |
| [FILM](../../source/data-model/other/film.md) | `language_id` | integer | no | identifier |  |  | → [LANGUAGE](../../source/data-model/other/language.md) |
| [FILM](../../source/data-model/other/film.md) | `original_language_id` | integer | yes | identifier |  |  | → [LANGUAGE](../../source/data-model/other/language.md) |
| [FILM](../../source/data-model/other/film.md) | `rental_duration` | smallint | no | number |  |  |  |
| [FILM](../../source/data-model/other/film.md) | `rental_rate` | numeric(4,2) | no | number |  |  |  |
| [FILM](../../source/data-model/other/film.md) | `length` | smallint | yes | number |  |  |  |
| [FILM](../../source/data-model/other/film.md) | `replacement_cost` | numeric(5,2) | no | amount |  |  |  |
| [FILM](../../source/data-model/other/film.md) | `rating` | mpaa_rating | yes | other |  |  |  |
| [FILM](../../source/data-model/other/film.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
| [FILM](../../source/data-model/other/film.md) | `special_features` | text[] | yes | text |  |  |  |
| [FILM](../../source/data-model/other/film.md) | `fulltext` | tsvector | no | other |  |  |  |
| [FILM](../../source/data-model/other/film.md) | `length_hours` | numeric(4,2) | yes | number |  |  |  |
| [INVENTORY](../../source/data-model/other/inventory.md) | `inventory_id` | integer | no | identifier |  |  |  |
| [INVENTORY](../../source/data-model/other/inventory.md) | `film_id` | integer | no | identifier |  |  | → [FILM](../../source/data-model/other/film.md) |
| [INVENTORY](../../source/data-model/other/inventory.md) | `store_id` | integer | no | identifier |  |  | → [STORE](../../source/data-model/other/store.md) |
| [INVENTORY](../../source/data-model/other/inventory.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
| [LANGUAGE](../../source/data-model/other/language.md) | `language_id` | integer | no | identifier |  |  |  |
| [LANGUAGE](../../source/data-model/other/language.md) | `name` | text | no | text |  |  |  |
| [LANGUAGE](../../source/data-model/other/language.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
| [PAYMENT](../../source/data-model/other/payment.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT](../../source/data-model/other/payment.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT](../../source/data-model/other/payment.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT](../../source/data-model/other/payment.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT](../../source/data-model/other/payment.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT](../../source/data-model/other/payment.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT](../../source/data-model/other/payment.md) | `uuid` | uuid | no | other |  |  |  |
| [RENTAL](../../source/data-model/other/rental.md) | `rental_id` | integer | no | identifier |  |  |  |
| [RENTAL](../../source/data-model/other/rental.md) | `rental_date` | timestamp with time zone | no | timestamp |  |  |  |
| [RENTAL](../../source/data-model/other/rental.md) | `inventory_id` | integer | no | identifier |  |  | → [INVENTORY](../../source/data-model/other/inventory.md) |
| [RENTAL](../../source/data-model/other/rental.md) | `customer_id` | integer | no | identifier |  |  | → [CUSTOMER](../../source/data-model/other/customer.md) |
| [RENTAL](../../source/data-model/other/rental.md) | `return_date` | timestamp with time zone | yes | timestamp |  |  |  |
| [RENTAL](../../source/data-model/other/rental.md) | `staff_id` | integer | no | identifier |  |  | → [STAFF](../../source/data-model/other/staff.md) |
| [RENTAL](../../source/data-model/other/rental.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
| [RENTAL](../../source/data-model/other/rental.md) | `uuid` | uuid | no | other |  |  |  |
| [STAFF](../../source/data-model/other/staff.md) | `staff_id` | integer | no | identifier |  |  |  |
| [STAFF](../../source/data-model/other/staff.md) | `first_name` | text | no | text |  |  |  |
| [STAFF](../../source/data-model/other/staff.md) | `last_name` | text | no | text |  |  |  |
| [STAFF](../../source/data-model/other/staff.md) | `address_id` | integer | no | identifier |  |  | → [ADDRESS](../../source/data-model/other/address.md) |
| [STAFF](../../source/data-model/other/staff.md) | `email` | text | yes | text |  |  |  |
| [STAFF](../../source/data-model/other/staff.md) | `store_id` | integer | no | identifier |  |  | → [STORE](../../source/data-model/other/store.md) |
| [STAFF](../../source/data-model/other/staff.md) | `active` | boolean | no | other |  |  |  |
| [STAFF](../../source/data-model/other/staff.md) | `username` | text | no | text |  |  |  |
| [STAFF](../../source/data-model/other/staff.md) | `password` | text | yes | text |  |  |  |
| [STAFF](../../source/data-model/other/staff.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
| [STAFF](../../source/data-model/other/staff.md) | `picture` | bytea | yes | other |  |  |  |
| [STORE](../../source/data-model/other/store.md) | `store_id` | integer | no | identifier |  |  |  |
| [STORE](../../source/data-model/other/store.md) | `manager_staff_id` | integer | no | identifier |  |  |  |
| [STORE](../../source/data-model/other/store.md) | `address_id` | integer | no | identifier |  |  | → [ADDRESS](../../source/data-model/other/address.md) |
| [STORE](../../source/data-model/other/store.md) | `last_update` | timestamp with time zone | no | timestamp |  |  |  |
