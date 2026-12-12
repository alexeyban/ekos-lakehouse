---
title: "PAYMENT"
order: 10
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.8e5630
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# PAYMENT

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 51061 row(s) when profiled

## What a row is

51061 row(s) when profiled.

## Columns

7 column(s). *Values* lists a coded column's values with their labels; *→* is the table a column points to — declared by the database, or *(code)* when only the application's code says so. Counts come from the profile; no value is ever read from a row.

required: yes (all 7 rows).

| column | type | key | notes |
|---|---|---|---|
| `payment_id` | integer | PK | default `nextval('payment_payment_id_seq'::regclass)`; 0 null(s), 51061 distinct when profiled |
| `customer_id` | integer |  | 0 null(s), 993 distinct when profiled |
| `staff_id` | integer |  | 0 null(s), 2 distinct when profiled |
| `rental_id` | integer |  | 0 null(s), 51051 distinct when profiled |
| `amount` | numeric(5,2) |  | 0 null(s), 18 distinct when profiled |
| `payment_date` | timestamp with time zone | PK | 0 null(s), 50788 distinct when profiled |
| `uuid` | uuid |  | default `uuidv7()`; 0 null(s), 51061 distinct when profiled |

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

## Writers and readers

_Declared by code only: no usage statistics were read for this source, so a writer outside the code would not show here._

| actor | name | declared |
|---|---|---|
| routine | [public.get_customer_balance](../../../source/logic/public.get_customer_balance.md) | read |
| routine | `rental_by_category` | read |
| routine | `sales_by_film_category` | read |
| routine | `sales_by_store` | read |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="table.payment.notes" -->
<!-- Business notes about this table. -->
<!-- /ekos:manual -->
