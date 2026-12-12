---
title: "Source-to-target mapping: bronze → silver"
order: 53
ekos_generated: true
doc_id: PR-STM
purpose: "One row per target column - source, expression, type conversion, defaults, null handling, rules."
owner: "Data Engineer"
status: generated
version: 2.fd2e41
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Source-to-target mapping: bronze → silver

Every silver column, parsed from the dbt SQL. Bronze row metadata (`_ekos_*`) is left out. Rule ids: [requirements and constraints](../../business/requirements.md), [business rules](../../business/business-rules.md).

Of 94 columns, 81 follow 3 pattern(s); the 13 others are listed below. Each model's page shows every one of its columns with its source and transform.

- 40 columns are read unchanged: `integer` (same).
- 23 columns are read unchanged: `varchar` (same).
- 18 columns are read unchanged: `timestamp(6) with time zone` (same).

Expression: pass-through (all 13 rows).

| Target column | Source column | Type (source → target) | Null handling | DQ tests | Rules |
|---|---|---|---|---|---|
| [public__customer.activebool](../../target/silver/tables/public__customer.md) | `bronze_public.customer.activebool` | `boolean` (same) | NULL fails the `not_null` test | not_null | CON-024 |
| [public__customer.create_date](../../target/silver/tables/public__customer.md) | `bronze_public.customer.create_date` | `date` (same) | NULL fails the `not_null` test | not_null | CON-024 |
| [public__customer.uuid](../../target/silver/tables/public__customer.md) | `bronze_public.customer.uuid` | `uuid` (same) | NULL fails the `not_null` test | not_null | CON-024 |
| [public__film.rental_rate](../../target/silver/tables/public__film.md) | `bronze_public.film.rental_rate` | `decimal(4,2)` (same) | NULL fails the `not_null` test | not_null | CON-025 |
| [public__film.replacement_cost](../../target/silver/tables/public__film.md) | `bronze_public.film.replacement_cost` | `decimal(5,2)` (same) | NULL fails the `not_null` test | not_null | CON-025 |
| [public__film.special_features](../../target/silver/tables/public__film.md) | `bronze_public.film.special_features` | `array(varchar)` (same) | kept as is | — |  |
| [public__film.length_hours](../../target/silver/tables/public__film.md) | `bronze_public.film.length_hours` | `decimal(4,2)` (same) | kept as is | — |  |
| [public__film_embedding.embedding](../../target/silver/tables/public__film_embedding.md) | `bronze_public.film_embedding.embedding` | `array(real)` (same) | NULL fails the `not_null` test | not_null | CON-028 |
| [public__payment.amount](../../target/silver/tables/public__payment.md) | `bronze_public.payment.amount` | `decimal(5,2)` (same) | NULL fails the `not_null` test | not_null | CON-031 |
| [public__payment.uuid](../../target/silver/tables/public__payment.md) | `bronze_public.payment.uuid` | `uuid` (same) | NULL fails the `not_null` test | not_null | CON-031 |
| [public__rental.uuid](../../target/silver/tables/public__rental.md) | `bronze_public.rental.uuid` | `uuid` (same) | NULL fails the `not_null` test | not_null | CON-032 |
| [public__staff.active](../../target/silver/tables/public__staff.md) | `bronze_public.staff.active` | `boolean` (same) | NULL fails the `not_null` test | not_null | CON-033 |
| [public__staff.picture](../../target/silver/tables/public__staff.md) | `bronze_public.staff.picture` | `varbinary` (same) | kept as is | — |  |
