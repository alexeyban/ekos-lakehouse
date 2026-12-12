---
title: "Error handling"
order: 86
ekos_generated: true
doc_id: PR-ERR
purpose: "Rejected and quarantined records, warnings and behaviour on test failure, per pipeline."
owner: "Data Engineer"
status: generated
version: 1.4a2c2c
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Error handling

What happens to records that cannot be loaded or do not pass a rule, layer by layer. The generated pipeline keeps no rejected-records or quarantine table: a row a filter drops is not stored, a failing test stops what depends on it.

## Bronze

No table was refused by the plan.

Columns whose values change on the way to Iceberg:

| Column | Source type | Bronze type | Class | Why |
|---|---|---|---|---|
| `bronze_public.film.rental_duration` | `smallint` | `integer` | widening | Iceberg has no smallint |
| `bronze_public.film.length` | `smallint` | `integer` | widening | Iceberg has no smallint |
| `bronze_public.film.fulltext` | `tsvector` | `varchar` | as_text | tsvector has no Iceberg type; PostgreSQL's text rendering is kept |

A source row deleted between loads becomes a tombstone (`_ekos_op = 'delete'`) when the table has key-set deletes; a failed load sets the table's health to `failing`.

## Silver, gold and translated models

| Transformation | Rows dropped | Masked columns | Tests that stop the build | Tests that warn |
|---|---|---|---|---|
| [TR-001 gold__rentals_by_customer_month](../target/transformations/TR-001-gold__rentals_by_customer_month.md) | rows where `rental.return_date` is NULL | — | 1 | 0 |
| [TR-002 gold__revenue_by_customer_month](../target/transformations/TR-002-gold__revenue_by_customer_month.md) | none | — | 1 | 0 |
| [TR-003 public__actor](../target/transformations/TR-003-public__actor.md) | none | — | 5 | 0 |
| [TR-004 public__address](../target/transformations/TR-004-public__address.md) | none | — | 8 | 0 |
| [TR-005 public__category](../target/transformations/TR-005-public__category.md) | none | — | 4 | 0 |
| [TR-006 public__city](../target/transformations/TR-006-public__city.md) | none | — | 6 | 0 |
| [TR-007 public__country](../target/transformations/TR-007-public__country.md) | none | — | 4 | 0 |
| [TR-008 public__customer](../target/transformations/TR-008-public__customer.md) | older versions of each customer_id; rows deleted in the source (tombstones) | — | 11 | 0 |
| [TR-009 public__film](../target/transformations/TR-009-public__film.md) | none | — | 12 | 0 |
| [TR-010 public__film_actor](../target/transformations/TR-010-public__film_actor.md) | none | — | 6 | 0 |
| [TR-011 public__film_category](../target/transformations/TR-011-public__film_category.md) | none | — | 6 | 0 |
| [TR-012 public__film_embedding](../target/transformations/TR-012-public__film_embedding.md) | none | — | 5 | 0 |
| [TR-013 public__inventory](../target/transformations/TR-013-public__inventory.md) | none | — | 7 | 0 |
| [TR-014 public__language](../target/transformations/TR-014-public__language.md) | none | — | 4 | 0 |
| [TR-015 public__payment](../target/transformations/TR-015-public__payment.md) | none | — | 8 | 0 |
| [TR-016 public__rental](../target/transformations/TR-016-public__rental.md) | older versions of each rental_id; rows deleted in the source (tombstones) | — | 11 | 0 |
| [TR-017 public__staff](../target/transformations/TR-017-public__staff.md) | none | — | 11 | 0 |
| [TR-018 public__store](../target/transformations/TR-018-public__store.md) | none | — | 6 | 0 |

## On test failure

- A test with the default severity (`error`) fails `dbt build`: the models downstream of it are skipped in that run, the run is recorded with `lakehouse run-report`, and the table's health becomes `failing`.
- A test with `severity: warn` (claims from application code) is recorded and the build continues.

## Escalation

<!-- ekos:manual id="error-handling-escalation" -->
_Who is told when a load or a test fails, and how records are corrected at the source._
<!-- /ekos:manual -->
