---
title: "Source-to-target mapping: source → bronze"
order: 52
ekos_generated: true
doc_id: PR-STM
purpose: "One row per target column - source, expression, type conversion, defaults, null handling, rules."
owner: "Data Engineer"
status: generated
version: 2.56f48e
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Source-to-target mapping: source → bronze

Every bronze column from the deployed plan's mapping: expression, the PostgreSQL → Iceberg type and its lossiness. Rule ids: [requirements and constraints](../../business/requirements.md), [business rules](../../business/business-rules.md).

Of 94 columns, 76 follow 3 pattern(s); the 18 others are listed below. Each model's page shows every one of its columns with its source and transform.

- 37 columns are read unchanged: `integer` (same).
- 21 columns are read unchanged: `text` → `varchar`.
- 18 columns are each `CAST("the column" AS timestamp(6) with time zone)`: `timestamp with time zone` → `timestamp(6) with time zone`.

| Target column | Source column | Expression | Type (source → target) | Default | Null handling | Rules |
|---|---|---|---|---|---|---|
| `bronze_public.customer.activebool` | [public.customer.activebool](../../source/data-model/other/customer.md) | pass-through | `boolean` (same) | source default | NOT NULL in the source | CON-008 |
| `bronze_public.customer.create_date` | [public.customer.create_date](../../source/data-model/other/customer.md) | pass-through | `date` (same) | source default | NOT NULL in the source | CON-008 |
| `bronze_public.customer.uuid` | [public.customer.uuid](../../source/data-model/other/customer.md) | pass-through | `uuid` (same) | source default | NOT NULL in the source | CON-008 |
| `bronze_public.film.release_year` | [public.film.release_year](../../source/data-model/other/film.md) | `CAST("release_year" AS integer)` | `year` → `integer` | — | nullable, kept as is | CON-009 |
| `bronze_public.film.rental_duration` | [public.film.rental_duration](../../source/data-model/other/film.md) | `CAST("rental_duration" AS integer)` | `smallint` → `integer` [widening] | source default | NOT NULL in the source | CON-009 |
| `bronze_public.film.rental_rate` | [public.film.rental_rate](../../source/data-model/other/film.md) | pass-through | `numeric(4,2)` → `decimal(4,2)` | source default | NOT NULL in the source | CON-009 |
| `bronze_public.film.length` | [public.film.length](../../source/data-model/other/film.md) | `CAST("length" AS integer)` | `smallint` → `integer` [widening] | — | nullable, kept as is | CON-009 |
| `bronze_public.film.replacement_cost` | [public.film.replacement_cost](../../source/data-model/other/film.md) | pass-through | `numeric(5,2)` → `decimal(5,2)` | source default | NOT NULL in the source | CON-009 |
| `bronze_public.film.rating` | [public.film.rating](../../source/data-model/other/film.md) | pass-through | `mpaa_rating` → `varchar` | source default | nullable, kept as is | CON-009 |
| `bronze_public.film.special_features` | [public.film.special_features](../../source/data-model/other/film.md) | `CAST("special_features" AS array(varchar))` | `text[]` → `array(varchar)` | — | nullable, kept as is | CON-009 |
| `bronze_public.film.fulltext` | [public.film.fulltext](../../source/data-model/other/film.md) | pass-through | `tsvector` → `varchar` [as_text] | — | NOT NULL in the source | CON-009 |
| `bronze_public.film.length_hours` | [public.film.length_hours](../../source/data-model/other/film.md) | pass-through | `numeric(4,2)` → `decimal(4,2)` | source default | nullable, kept as is | CON-009 |
| `bronze_public.film_embedding.embedding` | [public.film_embedding.embedding](../../source/data-model/film/film_embedding.md) | pass-through | `vector(20)` → `array(real)` | — | NOT NULL in the source | CON-012 |
| `bronze_public.payment.amount` | [public.payment.amount](../../source/data-model/other/payment.md) | pass-through | `numeric(5,2)` → `decimal(5,2)` | — | NOT NULL in the source | CON-015 |
| `bronze_public.payment.uuid` | [public.payment.uuid](../../source/data-model/other/payment.md) | pass-through | `uuid` (same) | source default | NOT NULL in the source | CON-015 |
| `bronze_public.rental.uuid` | [public.rental.uuid](../../source/data-model/other/rental.md) | pass-through | `uuid` (same) | source default | NOT NULL in the source | CON-016 |
| `bronze_public.staff.active` | [public.staff.active](../../source/data-model/other/staff.md) | pass-through | `boolean` (same) | source default | NOT NULL in the source | CON-017 |
| `bronze_public.staff.picture` | [public.staff.picture](../../source/data-model/other/staff.md) | pass-through | `bytea` → `varbinary` | — | nullable, kept as is | CON-017 |
