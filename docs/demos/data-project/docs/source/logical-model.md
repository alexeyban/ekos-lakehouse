---
title: "Source logical data model"
order: 6
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-LOG
purpose: "Entities, attributes, relationships and cardinality of the source, independent of the engine."
owner: "Data Architect"
status: generated
version: 1.fba883
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Source logical data model

Entities, attributes, relationships and cardinality of the source, independent of the engine. One diagram per functional area; the [physical model](../source/physical-model.md) has the engine's types and constraints.

## Logical types

| logical type | rule |
|---|---|
| identifier | a primary or foreign key column, or a numeric column named `…_ID` |
| flag | a yes/no column: the application model's boolean, or a one-character column named `IS…` |
| code | a column with a code list (see the table's *Codes*) |
| timestamp / date | an engine type with a time, or a date type |
| amount / quantity | a numeric column named for an amount (`AMT`, `PRICE`, `COST`, `TOTAL`, `BALANCE`) or a quantity (`QTY`) |
| number | any other numeric column |
| text | a character column |

## Cardinality

`||` the parent is required (the key column is not null), `|o` it may be missing; `o{` a parent has any number of children, `o|` at most one (the key is the child's whole primary key).

## Columns every table carries

These columns appear in at least half of the 71 tables and are left out of the diagrams: `AMOUNT`, `CUSTOMER_ID`, `PAYMENT_DATE`, `PAYMENT_ID`, `RENTAL_ID`, `STAFF_ID`, `UUID`.

## Areas

| area | tables | attributes |
|---|---|---|
| [FILM](../source/logical-model/film.md) | 3 | 9 |
| [OTHER](../source/logical-model/other.md) | 13 | 85 |
| [PAYMENT](../source/logical-model/payment.md) | 55 | 385 |
