---
title: "PAYMENT_P2022_07"
order: 7
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.88733c
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# PAYMENT_P2022_07

Area [PAYMENT](../../../source/data-model/payment/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 2334 row(s) when profiled

## What a row is

2334 row(s) when profiled.


## Columns

| column | type | key | not null | business name | references (code) | nulls | distinct |
|---|---|---|---|---|---|---|---|
| `payment_id` | integer | PK | yes |  |  | 0 | 2334 |
| `customer_id` | integer |  | yes |  |  | 0 | 590 |
| `staff_id` | integer |  | yes |  |  | 0 | 2 |
| `rental_id` | integer |  | yes |  |  | 0 | 2330 |
| `amount` | numeric(5,2) |  | yes |  |  | 0 | 18 |
| `payment_date` | timestamp with time zone | PK | yes |  |  | 0 | 2334 |
| `uuid` | uuid |  | yes |  |  | 0 | 2334 |

*references (code)* is the table the application model's code says a column points to; *Keys and references* below lists the constraints the database declares, then the references inferred from code and data. Counts come from the profile; no value is ever shown.

## Keys and references

**Declared — references**

_None._

**Declared — referenced by**

_None._

## How it changes

- updates: **no_updated_column**
- deletes: **never_deleted_in_code**
- change log: **unknown**
- evidence: 0 citation(s)
- status: **hypothesis**

## Notes

<!-- ekos:manual id="table.payment_p2022_07.notes" -->
_Business notes about this table._
<!-- /ekos:manual -->
