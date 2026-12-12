---
title: "Source physical data model"
order: 7
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.b54e99
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Source physical data model

The source as the database states it: engine types, nullability and declared constraints. Each table's page under [data model](../source/data-model/index.md) is the detail.


Indexes, partitions and tablespaces are not recorded by EKOS's catalog readers, so they are not listed here.

## Areas

| area | tables | columns | with a primary key | foreign keys | check constraints |
|---|---|---|---|---|---|
| [FILM](../source/data-model/film/index.md) | 3 | 9 | 3 | 5 | 0 |
| [OTHER](../source/data-model/other/index.md) | 13 | 85 | 13 | 14 | 0 |
| [PAYMENT](../source/data-model/payment/index.md) | 55 | 385 | 55 | 18 | 0 |

## Engine types in use

| type | columns |
|---|---|
| `integer` | 257 |
| `timestamp with time zone` | 73 |
| `numeric` | 59 |
| `uuid` | 58 |
| `text` | 21 |
| `boolean` | 2 |
| `smallint` | 2 |
| `bytea` | 1 |
| `date` | 1 |
| `mpaa_rating` | 1 |
| `text[]` | 1 |
| `tsvector` | 1 |
| `vector` | 1 |
| `year` | 1 |
