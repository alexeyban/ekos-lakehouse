---
title: "Data quality rules"
order: 65
ekos_generated: true
doc_id: DQ-RULES
purpose: "Every rule with id, dimension, threshold, severity, kind and last result."
owner: "Data Steward"
status: generated
version: 2.5277f5
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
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

Expression: source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes (all 16 rows).

Dimension: Accuracy (all 16 rows).

Threshold: 0 divergences in every tier; the planted control detected (all 16 rows).

Severity: Critical (all 16 rows).

Kind: technical (all 16 rows).

Last result: ✅ green (all 16 rows).

| Rule | Dataset |
|---|---|
| DQ-008 | [public.actor](../source/data-model/other/actor.md) |
| DQ-009 | [public.address](../source/data-model/other/address.md) |
| DQ-010 | [public.category](../source/data-model/other/category.md) |
| DQ-011 | [public.city](../source/data-model/other/city.md) |
| DQ-012 | [public.country](../source/data-model/other/country.md) |
| DQ-013 | [public.customer](../source/data-model/other/customer.md) |
| DQ-014 | [public.film](../source/data-model/other/film.md) |
| DQ-015 | [public.film_actor](../source/data-model/film/film_actor.md) |
| DQ-016 | [public.film_category](../source/data-model/film/film_category.md) |
| DQ-017 | [public.film_embedding](../source/data-model/film/film_embedding.md) |
| DQ-018 | [public.inventory](../source/data-model/other/inventory.md) |
| DQ-019 | [public.language](../source/data-model/other/language.md) |
| DQ-020 | [public.payment](../source/data-model/other/payment.md) |
| DQ-021 | [public.rental](../source/data-model/other/rental.md) |
| DQ-022 | [public.staff](../source/data-model/other/staff.md) |
| DQ-023 | [public.store](../source/data-model/other/store.md) |

## Rules by pattern

| Check | Rules | Datasets | Dimension | Severity | Results |
|---|---|---|---|---|---|
| `the column IS NOT NULL` | 78 | 16 | Completeness | Critical | not run 78 |
| `the column IN (SELECT the column FROM …)` | 18 | 11 | Consistency | Critical | not run 18 |
| one row per `the column` | 13 | 13 | Uniqueness | Critical | not run 13 |

Each dataset's page lists its own tests with their last results; `_model/dq-rules.yaml` holds every rule with its id.

## Other rules by dataset

### [public__film](../target/silver/tables/public__film.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-073 | `original_language_id` | `original_language_id IN (SELECT language_id FROM public__language)` | Consistency | 100 % (no failing row) | Critical | technical | not run |
| DQ-074 | `rating` | `rating` is one of `G`, `PG`, `PG-13`, `R`, `NC-17` (label unknown) | Validity | 100 % (no failing row) | Critical | technical | not run |

### [public__film_actor](../target/silver/tables/public__film_actor.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-079 | — | one row per (`actor_id`, `film_id`) | Uniqueness | 100 % (no failing row) | Critical | technical | not run |

### [public__film_category](../target/silver/tables/public__film_category.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-085 | — | one row per (`film_id`, `category_id`) | Uniqueness | 100 % (no failing row) | Critical | technical | not run |

### [public__payment](../target/silver/tables/public__payment.md) (silver)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-107 | — | one row per (`payment_date`, `payment_id`) | Uniqueness | 100 % (no failing row) | Critical | technical | not run |

### [gold__rentals_by_customer_month](../target/gold/marts/rentals_by_customer_month.md) (gold)

| Rule | Column | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|---|
| DQ-024 | — | singular test `dbt/tests/gold/gold__rentals_by_customer_month__rentals_reconciles.sql` | Validity | 100 % (no row returned) | Critical | business | not run |
| DQ-027 | — | one row per (`customer`, `month`) | Uniqueness | 100 % (no failing row) | Critical | technical | not run |

### [gold__revenue_by_customer_month](../target/gold/marts/revenue_by_customer_month.md) (gold)

| Rule | Expression | Dimension | Threshold | Severity | Kind | Last result |
|---|---|---|---|---|---|---|
| DQ-025 | singular test `dbt/tests/gold/gold__revenue_by_customer_month__payments_reconciles.sql` | Validity | 100 % (no row returned) | Critical | business | not run |
| DQ-026 | singular test `dbt/tests/gold/gold__revenue_by_customer_month__revenue_reconciles.sql` | Validity | 100 % (no row returned) | Critical | business | not run |
| DQ-028 | one row per (`customer`, `month`) | Uniqueness | 100 % (no failing row) | Critical | technical | not run |

## Generated project (`lakehouse check`)

Severity: Medium (all 7 rows).

Kind: technical (all 7 rows).

Last result: ✅ pass (all 7 rows).

| Rule | Expression | Dimension | Threshold |
|---|---|---|---|
| DQ-001 | `lakehouse check`: models and columns with a description, from the model YAML in dbt/models/silver/ | Completeness | documentation met as `lakehouse check` decides |
| DQ-002 | `lakehouse check`: each generated file against the manifest of what generate wrote (edits) and against what the deployed plan generates now (staleness) | Consistency | drift met as `lakehouse check` decides |
| DQ-003 | `lakehouse check`: each silver column's column_lineage in the ledger (EKOS dbt analyzer) equals its bronze column; masked columns excluded as computed | Completeness | lineage met as `lakehouse check` decides |
| DQ-004 | `lakehouse check`: sqlfluff lint with the generated .sqlfluff (dialect trino, core rules) | Consistency | lint met as `lakehouse check` decides |
| DQ-005 | `lakehouse check`: models with a key that test it unique, from the model YAML in dbt/models/silver/ | Completeness | test_coverage.keys met as `lakehouse check` decides |
| DQ-006 | `lakehouse check`: NOT NULL and key columns with a not_null test, from the model YAML in dbt/models/silver/ | Completeness | test_coverage.not_null met as `lakehouse check` decides |
| DQ-007 | `lakehouse check`: single-column foreign keys to planned tables with a relationships test, from the model YAML in dbt/models/silver/ | Completeness | test_coverage.relationships met as `lakehouse check` decides |
