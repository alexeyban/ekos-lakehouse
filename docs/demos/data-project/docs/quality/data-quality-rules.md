---
title: "Data quality rules"
order: 65
ekos_generated: true
doc_id: DQ-RULES
purpose: "Every rule with id, dimension, threshold, severity, kind and last result."
owner: "Data Steward"
status: generated
version: 1.3a4859
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Data quality rules

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

Every rule in one form: id, dataset, expression, dimension, threshold, severity, kind and last result. Each dbt test (generated or written), each singular test, each table's reconciliation and each `lakehouse check` metric is one rule. **Technical** rules come from source constraints and the generators; **business** rules check a business rule (`BR-nnn`), a claim from application code, or were described by a person. Severity: a test that fails the build is Critical, a `warn` test High, a check metric Medium; `[governance.severity]` in `lakehouse-docs.toml` overrides one by id.

## Failing rules

_None in the collected evidence._

## Summary

| Dimension | Technical | Business | Failing |
|---|---|---|---|
| Accuracy | 16 | 0 | 0 |
| Completeness | 83 | 0 | 0 |
| Consistency | 21 | 0 | 0 |
| Uniqueness | 18 | 0 | 0 |
| Validity | 1 | 3 | 0 |

142 rules; 119 without a result in this evidence.

## Source → bronze reconciliation

| Rule | Dataset | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|---|
| DQ-008 | [public.actor](../source/tables/public.actor.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-009 | [public.address](../source/tables/public.address.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-010 | [public.category](../source/tables/public.category.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-011 | [public.city](../source/tables/public.city.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-012 | [public.country](../source/tables/public.country.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-013 | [public.customer](../source/tables/public.customer.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-014 | [public.film](../source/tables/public.film.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-015 | [public.film_actor](../source/tables/public.film_actor.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-016 | [public.film_category](../source/tables/public.film_category.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-017 | [public.film_embedding](../source/tables/public.film_embedding.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-018 | [public.inventory](../source/tables/public.inventory.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-019 | [public.language](../source/tables/public.language.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-020 | [public.payment](../source/tables/public.payment.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-021 | [public.rental](../source/tables/public.rental.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-022 | [public.staff](../source/tables/public.staff.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |
| DQ-023 | [public.store](../source/tables/public.store.md) | — | source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes | Accuracy | 0 divergences in every tier; the planted control detected | Critical | technical | ✅ green |

## Rules by dataset

### [public__actor](../target/silver/tables/public__actor.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-029 | `actor_id` | `actor_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-030 | `actor_id` | one row per `actor_id` | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-031 | `first_name` | `first_name IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-032 | `last_name` | `last_name IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-033 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__address](../target/silver/tables/public__address.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-034 | `address` | `address IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-035 | `address_id` | `address_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-036 | `address_id` | one row per `address_id` | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-037 | `city_id` | `city_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-038 | `city_id` | `city_id IN (SELECT city_id FROM public__city)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-039 | `district` | `district IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-040 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-041 | `phone` | `phone IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__category](../target/silver/tables/public__category.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-042 | `category_id` | `category_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-043 | `category_id` | one row per `category_id` | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-044 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-045 | `name` | `name IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__city](../target/silver/tables/public__city.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-046 | `city` | `city IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-047 | `city_id` | `city_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-048 | `city_id` | one row per `city_id` | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-049 | `country_id` | `country_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-050 | `country_id` | `country_id IN (SELECT country_id FROM public__country)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-051 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__country](../target/silver/tables/public__country.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-052 | `country` | `country IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-053 | `country_id` | `country_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-054 | `country_id` | one row per `country_id` | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-055 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__customer](../target/silver/tables/public__customer.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-056 | `activebool` | `activebool IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-057 | `address_id` | `address_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-058 | `address_id` | `address_id IN (SELECT address_id FROM public__address)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-059 | `create_date` | `create_date IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-060 | `customer_id` | `customer_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-061 | `customer_id` | one row per `customer_id` | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-062 | `first_name` | `first_name IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-063 | `last_name` | `last_name IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-064 | `store_id` | `store_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-065 | `store_id` | `store_id IN (SELECT store_id FROM public__store)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-066 | `uuid` | `uuid IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__film](../target/silver/tables/public__film.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-067 | `film_id` | `film_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-068 | `film_id` | one row per `film_id` | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-069 | `fulltext` | `fulltext IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-070 | `language_id` | `language_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-071 | `language_id` | `language_id IN (SELECT language_id FROM public__language)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-072 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-073 | `original_language_id` | `original_language_id IN (SELECT language_id FROM public__language)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-074 | `rating` | `rating IN ('G', 'PG', 'PG-13', 'R', 'NC-17')` | Validity | 100 % (no failing row) | Critical | technical | not run |
| DQ-075 | `rental_duration` | `rental_duration IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-076 | `rental_rate` | `rental_rate IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-077 | `replacement_cost` | `replacement_cost IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-078 | `title` | `title IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__film_actor](../target/silver/tables/public__film_actor.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-079 | — | one row per (`actor_id`, `film_id`) | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-080 | `actor_id` | `actor_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-081 | `actor_id` | `actor_id IN (SELECT actor_id FROM public__actor)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-082 | `film_id` | `film_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-083 | `film_id` | `film_id IN (SELECT film_id FROM public__film)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-084 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__film_category](../target/silver/tables/public__film_category.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-085 | — | one row per (`film_id`, `category_id`) | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-086 | `category_id` | `category_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-087 | `category_id` | `category_id IN (SELECT category_id FROM public__category)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-088 | `film_id` | `film_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-089 | `film_id` | `film_id IN (SELECT film_id FROM public__film)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-090 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__film_embedding](../target/silver/tables/public__film_embedding.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-091 | `embedding` | `embedding IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-092 | `film_id` | `film_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-093 | `film_id` | `film_id IN (SELECT film_id FROM public__film)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-094 | `film_id` | one row per `film_id` | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-095 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__inventory](../target/silver/tables/public__inventory.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-096 | `film_id` | `film_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-097 | `film_id` | `film_id IN (SELECT film_id FROM public__film)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-098 | `inventory_id` | `inventory_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-099 | `inventory_id` | one row per `inventory_id` | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-100 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-101 | `store_id` | `store_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-102 | `store_id` | `store_id IN (SELECT store_id FROM public__store)` | Consistency | 100 % (no failing row) | Critical | technical | not run |

### [public__language](../target/silver/tables/public__language.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-103 | `language_id` | `language_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-104 | `language_id` | one row per `language_id` | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-105 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-106 | `name` | `name IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__payment](../target/silver/tables/public__payment.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-107 | — | one row per (`payment_date`, `payment_id`) | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-108 | `amount` | `amount IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-109 | `customer_id` | `customer_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-110 | `payment_date` | `payment_date IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-111 | `payment_id` | `payment_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-112 | `rental_id` | `rental_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-113 | `staff_id` | `staff_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-114 | `uuid` | `uuid IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__rental](../target/silver/tables/public__rental.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-115 | `customer_id` | `customer_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-116 | `customer_id` | `customer_id IN (SELECT customer_id FROM public__customer)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-117 | `inventory_id` | `inventory_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-118 | `inventory_id` | `inventory_id IN (SELECT inventory_id FROM public__inventory)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-119 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-120 | `rental_date` | `rental_date IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-121 | `rental_id` | `rental_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-122 | `rental_id` | one row per `rental_id` | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-123 | `staff_id` | `staff_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-124 | `staff_id` | `staff_id IN (SELECT staff_id FROM public__staff)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-125 | `uuid` | `uuid IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__staff](../target/silver/tables/public__staff.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-126 | `active` | `active IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-127 | `address_id` | `address_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-128 | `address_id` | `address_id IN (SELECT address_id FROM public__address)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-129 | `first_name` | `first_name IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-130 | `last_name` | `last_name IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-131 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-132 | `staff_id` | `staff_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-133 | `staff_id` | one row per `staff_id` | Uniqueness | 100 % (no failing row) | Critical | technical | not run |
| DQ-134 | `store_id` | `store_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-135 | `store_id` | `store_id IN (SELECT store_id FROM public__store)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-136 | `username` | `username IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |

### [public__store](../target/silver/tables/public__store.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-137 | `address_id` | `address_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-138 | `address_id` | `address_id IN (SELECT address_id FROM public__address)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-139 | `last_update` | `last_update IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-140 | `manager_staff_id` | `manager_staff_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-141 | `store_id` | `store_id IS NOT NULL` | Completeness | 100 % (no failing row) | Critical | technical | not run |
| DQ-142 | `store_id` | one row per `store_id` | Uniqueness | 100 % (no failing row) | Critical | technical | not run |

### [gold__rentals_by_customer_month](../target/gold/marts/rentals_by_customer_month.md) (gold)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-024 | — | singular test `dbt/tests/gold/gold__rentals_by_customer_month__rentals_reconciles.sql` | Validity | 100 % (no row returned) | Critical | business | not run |
| DQ-027 | — | one row per (`customer`, `month`) | Uniqueness | 100 % (no failing row) | Critical | technical | not run |

### [gold__revenue_by_customer_month](../target/gold/marts/revenue_by_customer_month.md) (gold)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-025 | — | singular test `dbt/tests/gold/gold__revenue_by_customer_month__payments_reconciles.sql` | Validity | 100 % (no row returned) | Critical | business | not run |
| DQ-026 | — | singular test `dbt/tests/gold/gold__revenue_by_customer_month__revenue_reconciles.sql` | Validity | 100 % (no row returned) | Critical | business | not run |
| DQ-028 | — | one row per (`customer`, `month`) | Uniqueness | 100 % (no failing row) | Critical | technical | not run |

## Generated project (`lakehouse check`)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-001 | — | `lakehouse check`: models and columns with a description, from the model YAML in dbt/models/silver/ | Completeness | documentation met as `lakehouse check` decides | Medium | technical | ✅ pass |
| DQ-002 | — | `lakehouse check`: each generated file against the manifest of what generate wrote (edits) and against what the deployed plan generates now (staleness) | Consistency | drift met as `lakehouse check` decides | Medium | technical | ✅ pass |
| DQ-003 | — | `lakehouse check`: each silver column's column_lineage in the ledger (EKOS dbt analyzer) equals its bronze column; masked columns excluded as computed | Completeness | lineage met as `lakehouse check` decides | Medium | technical | ✅ pass |
| DQ-004 | — | `lakehouse check`: sqlfluff lint with the generated .sqlfluff (dialect trino, core rules) | Consistency | lint met as `lakehouse check` decides | Medium | technical | ✅ pass |
| DQ-005 | — | `lakehouse check`: models with a key that test it unique, from the model YAML in dbt/models/silver/ | Completeness | test_coverage.keys met as `lakehouse check` decides | Medium | technical | ✅ pass |
| DQ-006 | — | `lakehouse check`: NOT NULL and key columns with a not_null test, from the model YAML in dbt/models/silver/ | Completeness | test_coverage.not_null met as `lakehouse check` decides | Medium | technical | ✅ pass |
| DQ-007 | — | `lakehouse check`: single-column foreign keys to planned tables with a relationships test, from the model YAML in dbt/models/silver/ | Completeness | test_coverage.relationships met as `lakehouse check` decides | Medium | technical | ✅ pass |
