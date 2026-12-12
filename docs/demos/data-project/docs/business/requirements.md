---
title: "Requirements and implemented constraints"
order: 13
ekos_generated: true
doc_id: BUS-REQ
purpose: "Stated requirements (REQ) and the constraints the systems already enforce (CON)."
owner: "Business Analyst"
status: generated
version: 1.c11066
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Requirements and implemented constraints

**Implemented constraints. No stated requirements were provided.** Add them in this format:

```yaml
# <pipeline>/docs/requirements.yaml (or `requirements = [...]` in lakehouse-docs.toml)
requirements:
  - id: REQ-001              # optional: kept when free, else the next number
    title: Monthly revenue per customer
    text: Finance needs revenue per customer and month, net of refunds.
    source: Retention team brief, 2026-10
    implemented_by: [rentals_by_customer_month.revenue]
```
A mart can also state `implements: [REQ-001]` in its front matter.

## Implemented constraints

What the source and the pipeline enforce, with where each is checked and the last result.

| ID | Constraint | Kind | Enforced by | Checked by | Evidence |
|---|---|---|---|---|---|
| CON-001 | `gold.rentals_by_customer_month` has one row per `customer`, `month`. | grain | mart definition `marts/rentals_by_customer_month.md` (grain) | unique combination (customer, month) on `gold__rentals_by_customer_month`: not run |  |
| CON-002 | `gold.revenue_by_customer_month` has one row per `customer`, `month`. | grain | mart definition `marts/revenue_by_customer_month.md` (grain) | unique combination (customer, month) on `gold__revenue_by_customer_month`: not run |  |
| CON-003 | `bronze_public.actor` holds every row of `public.actor` as of the last load (full). | load mode | bronze loader, plan decision for `public.actor` | — | about 200 rows |
| CON-004 | `bronze_public.address` holds every row of `public.address` as of the last load (full). | load mode | bronze loader, plan decision for `public.address` | — | about 1003 rows |
| CON-005 | `bronze_public.category` holds every row of `public.category` as of the last load (full). | load mode | bronze loader, plan decision for `public.category` | — | about 16 rows |
| CON-006 | `bronze_public.city` holds every row of `public.city` as of the last load (full). | load mode | bronze loader, plan decision for `public.city` | — | about 600 rows |
| CON-007 | `bronze_public.country` holds every row of `public.country` as of the last load (full). | load mode | bronze loader, plan decision for `public.country` | — | about 109 rows |
| CON-008 | `bronze_public.customer` holds every row of `public.customer` as of the last load (incremental on `last_update`; source deletes found by a key-set diff and kept as tombstones). | load mode | bronze loader, plan decision for `public.customer` | — | last_update declared as the watermark in settings; trigger last_updated runs last_updated() before every update and assigns NEW.last_update; last_updated() body sha256 df2a5d93f0f45c50; primary key (customer_id) allows a key-set diff for deletes |
| CON-009 | `bronze_public.film` holds every row of `public.film` as of the last load (full). | load mode | bronze loader, plan decision for `public.film` | — | about 1000 rows |
| CON-010 | `bronze_public.film_actor` holds every row of `public.film_actor` as of the last load (full). | load mode | bronze loader, plan decision for `public.film_actor` | — | about 5462 rows |
| CON-011 | `bronze_public.film_category` holds every row of `public.film_category` as of the last load (full). | load mode | bronze loader, plan decision for `public.film_category` | — | about 2367 rows |
| CON-012 | `bronze_public.film_embedding` holds every row of `public.film_embedding` as of the last load (full). | load mode | bronze loader, plan decision for `public.film_embedding` | — | about 1000 rows |
| CON-013 | `bronze_public.inventory` holds every row of `public.inventory` as of the last load (full). | load mode | bronze loader, plan decision for `public.inventory` | — | about 4581 rows |
| CON-014 | `bronze_public.language` holds every row of `public.language` as of the last load (full). | load mode | bronze loader, plan decision for `public.language` | — | about 6 rows |
| CON-015 | `bronze_public.payment` holds every row of `public.payment` as of the last load (full). | load mode | bronze loader, plan decision for `public.payment` | — | about 51061 rows |
| CON-016 | `bronze_public.rental` holds every row of `public.rental` as of the last load (incremental on `last_update`; source deletes found by a key-set diff and kept as tombstones). | load mode | bronze loader, plan decision for `public.rental` | — | last_update declared as the watermark in settings; trigger last_updated runs last_updated() before every update and assigns NEW.last_update; last_updated() body sha256 df2a5d93f0f45c50; primary key (rental_id) allows a key-set diff for deletes |
| CON-017 | `bronze_public.staff` holds every row of `public.staff` as of the last load (full). | load mode | bronze loader, plan decision for `public.staff` | — | about 1500 rows |
| CON-018 | `bronze_public.store` holds every row of `public.store` as of the last load (full). | load mode | bronze loader, plan decision for `public.store` | — | about 500 rows |
| CON-019 | `silver_public.actor`: `actor_id`, `first_name`, `last_name`, `last_update` never NULL. | not null | NOT NULL columns of `public.actor` | not_null on `public__actor` (4 columns): not run 4 | the source column is NOT NULL |
| CON-020 | `silver_public.address`: `address`, `address_id`, `city_id`, `district`, `last_update`, `phone` never NULL. | not null | NOT NULL columns of `public.address` | not_null on `public__address` (6 columns): not run 6 | the source column is NOT NULL |
| CON-021 | `silver_public.category`: `category_id`, `last_update`, `name` never NULL. | not null | NOT NULL columns of `public.category` | not_null on `public__category` (3 columns): not run 3 | the source column is NOT NULL |
| CON-022 | `silver_public.city`: `city`, `city_id`, `country_id`, `last_update` never NULL. | not null | NOT NULL columns of `public.city` | not_null on `public__city` (4 columns): not run 4 | the source column is NOT NULL |
| CON-023 | `silver_public.country`: `country`, `country_id`, `last_update` never NULL. | not null | NOT NULL columns of `public.country` | not_null on `public__country` (3 columns): not run 3 | the source column is NOT NULL |
| CON-024 | `silver_public.customer`: `activebool`, `address_id`, `create_date`, `customer_id`, `first_name`, `last_name`, `store_id`, `uuid` never NULL. | not null | NOT NULL columns of `public.customer` | not_null on `public__customer` (8 columns): not run 8 | the source column is NOT NULL |
| CON-025 | `silver_public.film`: `film_id`, `fulltext`, `language_id`, `last_update`, `rental_duration`, `rental_rate`, `replacement_cost`, `title` never NULL. | not null | NOT NULL columns of `public.film` | not_null on `public__film` (8 columns): not run 8 | the source column is NOT NULL |
| CON-026 | `silver_public.film_actor`: `actor_id`, `film_id`, `last_update` never NULL. | not null | NOT NULL columns of `public.film_actor` | not_null on `public__film_actor` (3 columns): not run 3 | the source column is NOT NULL |
| CON-027 | `silver_public.film_category`: `category_id`, `film_id`, `last_update` never NULL. | not null | NOT NULL columns of `public.film_category` | not_null on `public__film_category` (3 columns): not run 3 | the source column is NOT NULL |
| CON-028 | `silver_public.film_embedding`: `embedding`, `film_id`, `last_update` never NULL. | not null | NOT NULL columns of `public.film_embedding` | not_null on `public__film_embedding` (3 columns): not run 3 | the source column is NOT NULL |
| CON-029 | `silver_public.inventory`: `film_id`, `inventory_id`, `last_update`, `store_id` never NULL. | not null | NOT NULL columns of `public.inventory` | not_null on `public__inventory` (4 columns): not run 4 | the source column is NOT NULL |
| CON-030 | `silver_public.language`: `language_id`, `last_update`, `name` never NULL. | not null | NOT NULL columns of `public.language` | not_null on `public__language` (3 columns): not run 3 | the source column is NOT NULL |
| CON-031 | `silver_public.payment`: `amount`, `customer_id`, `payment_date`, `payment_id`, `rental_id`, `staff_id`, `uuid` never NULL. | not null | NOT NULL columns of `public.payment` | not_null on `public__payment` (7 columns): not run 7 | the source column is NOT NULL |
| CON-032 | `silver_public.rental`: `customer_id`, `inventory_id`, `last_update`, `rental_date`, `rental_id`, `staff_id`, `uuid` never NULL. | not null | NOT NULL columns of `public.rental` | not_null on `public__rental` (7 columns): not run 7 | the source column is NOT NULL |
| CON-033 | `silver_public.staff`: `active`, `address_id`, `first_name`, `last_name`, `last_update`, `staff_id`, `store_id`, `username` never NULL. | not null | NOT NULL columns of `public.staff` | not_null on `public__staff` (8 columns): not run 8 | the source column is NOT NULL |
| CON-034 | `silver_public.store`: `address_id`, `last_update`, `manager_staff_id`, `store_id` never NULL. | not null | NOT NULL columns of `public.store` | not_null on `public__store` (4 columns): not run 4 | the source column is NOT NULL |
| CON-035 | `silver_public.actor` has one row per `actor_id`. | primary key | source primary key of `public.actor` | unique on `public__actor`: not run | the source's primary key |
| CON-036 | `silver_public.address` has one row per `address_id`. | primary key | source primary key of `public.address` | unique on `public__address`: not run | the source's primary key |
| CON-037 | `silver_public.category` has one row per `category_id`. | primary key | source primary key of `public.category` | unique on `public__category`: not run | the source's primary key |
| CON-038 | `silver_public.city` has one row per `city_id`. | primary key | source primary key of `public.city` | unique on `public__city`: not run | the source's primary key |
| CON-039 | `silver_public.country` has one row per `country_id`. | primary key | source primary key of `public.country` | unique on `public__country`: not run | the source's primary key |
| CON-040 | `silver_public.customer` has one row per `customer_id`. | primary key | source primary key of `public.customer` | unique on `public__customer`: not run | the source's primary key |
| CON-041 | `silver_public.film` has one row per `film_id`. | primary key | source primary key of `public.film` | unique on `public__film`: not run | the source's primary key |
| CON-042 | `silver_public.film_actor` has one row per `actor_id`, `film_id`. | primary key | source primary key of `public.film_actor` | unique combination (actor_id, film_id) on `public__film_actor`: not run | the source's primary key |
| CON-043 | `silver_public.film_category` has one row per `film_id`, `category_id`. | primary key | source primary key of `public.film_category` | unique combination (film_id, category_id) on `public__film_category`: not run | the source's primary key |
| CON-044 | `silver_public.film_embedding` has one row per `film_id`. | primary key | source primary key of `public.film_embedding` | unique on `public__film_embedding`: not run | the source's primary key |
| CON-045 | `silver_public.inventory` has one row per `inventory_id`. | primary key | source primary key of `public.inventory` | unique on `public__inventory`: not run | the source's primary key |
| CON-046 | `silver_public.language` has one row per `language_id`. | primary key | source primary key of `public.language` | unique on `public__language`: not run | the source's primary key |
| CON-047 | `silver_public.payment` has one row per `payment_date`, `payment_id`. | primary key | source primary key of `public.payment` | unique combination (payment_date, payment_id) on `public__payment`: not run | the source's primary key |
| CON-048 | `silver_public.rental` has one row per `rental_id`. | primary key | source primary key of `public.rental` | unique on `public__rental`: not run | the source's primary key |
| CON-049 | `silver_public.staff` has one row per `staff_id`. | primary key | source primary key of `public.staff` | unique on `public__staff`: not run | the source's primary key |
| CON-050 | `silver_public.store` has one row per `store_id`. | primary key | source primary key of `public.store` | unique on `public__store`: not run | the source's primary key |
| CON-051 | `public__address`.`city_id` references public__city.city_id. | foreign key | foreign key of `public.address` | relationships → public__city.city_id on `public__address`: not run | foreign key address_city_id_fkey |
| CON-052 | `public__city`.`country_id` references public__country.country_id. | foreign key | foreign key of `public.city` | relationships → public__country.country_id on `public__city`: not run | foreign key city_country_id_fkey |
| CON-053 | `public__customer`.`address_id` references public__address.address_id. | foreign key | foreign key of `public.customer` | relationships → public__address.address_id on `public__customer`: not run | foreign key customer_address_id_fkey |
| CON-054 | `public__customer`.`store_id` references public__store.store_id. | foreign key | foreign key of `public.customer` | relationships → public__store.store_id on `public__customer`: not run | foreign key customer_store_id_fkey |
| CON-055 | `public__film`.`language_id` references public__language.language_id. | foreign key | foreign key of `public.film` | relationships → public__language.language_id on `public__film`: not run | foreign key film_language_id_fkey |
| CON-056 | `public__film`.`original_language_id` references public__language.language_id. | foreign key | foreign key of `public.film` | relationships → public__language.language_id on `public__film`: not run | foreign key film_original_language_id_fkey |
| CON-057 | `public__film`.`rating` takes only the values `G`, `PG`, `PG-13`, `R`, `NC-17`. | allowed values | allowed values of `public.film` | accepted_values ['G', 'PG', 'PG-13', 'R', 'NC-17'] on `public__film`: not run | the labels of enum type mpaa_rating |
| CON-058 | `public__film_actor`.`actor_id` references public__actor.actor_id. | foreign key | foreign key of `public.film_actor` | relationships → public__actor.actor_id on `public__film_actor`: not run | foreign key film_actor_actor_id_fkey |
| CON-059 | `public__film_actor`.`film_id` references public__film.film_id. | foreign key | foreign key of `public.film_actor` | relationships → public__film.film_id on `public__film_actor`: not run | foreign key film_actor_film_id_fkey |
| CON-060 | `public__film_category`.`category_id` references public__category.category_id. | foreign key | foreign key of `public.film_category` | relationships → public__category.category_id on `public__film_category`: not run | foreign key film_category_category_id_fkey |
| CON-061 | `public__film_category`.`film_id` references public__film.film_id. | foreign key | foreign key of `public.film_category` | relationships → public__film.film_id on `public__film_category`: not run | foreign key film_category_film_id_fkey |
| CON-062 | `public__film_embedding`.`film_id` references public__film.film_id. | foreign key | foreign key of `public.film_embedding` | relationships → public__film.film_id on `public__film_embedding`: not run | foreign key film_embedding_film_id_fkey |
| CON-063 | `public__inventory`.`film_id` references public__film.film_id. | foreign key | foreign key of `public.inventory` | relationships → public__film.film_id on `public__inventory`: not run | foreign key inventory_film_id_fkey |
| CON-064 | `public__inventory`.`store_id` references public__store.store_id. | foreign key | foreign key of `public.inventory` | relationships → public__store.store_id on `public__inventory`: not run | foreign key inventory_store_id_fkey |
| CON-065 | `public__rental`.`customer_id` references public__customer.customer_id. | foreign key | foreign key of `public.rental` | relationships → public__customer.customer_id on `public__rental`: not run | foreign key rental_customer_id_fkey |
| CON-066 | `public__rental`.`inventory_id` references public__inventory.inventory_id. | foreign key | foreign key of `public.rental` | relationships → public__inventory.inventory_id on `public__rental`: not run | foreign key rental_inventory_id_fkey |
| CON-067 | `public__rental`.`staff_id` references public__staff.staff_id. | foreign key | foreign key of `public.rental` | relationships → public__staff.staff_id on `public__rental`: not run | foreign key rental_staff_id_fkey |
| CON-068 | `public__staff`.`address_id` references public__address.address_id. | foreign key | foreign key of `public.staff` | relationships → public__address.address_id on `public__staff`: not run | foreign key staff_address_id_fkey |
| CON-069 | `public__staff`.`store_id` references public__store.store_id. | foreign key | foreign key of `public.staff` | relationships → public__store.store_id on `public__staff`: not run | foreign key staff_store_id_fkey |
| CON-070 | `public__store`.`address_id` references public__address.address_id. | foreign key | foreign key of `public.store` | relationships → public__address.address_id on `public__store`: not run | foreign key store_address_id_fkey |
