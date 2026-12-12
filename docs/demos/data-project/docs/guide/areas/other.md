---
title: "Other tables"
order: 5
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.d79691
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Other tables

The other tables area groups 13 core entities described in this guide; 0 other business table(s) of the area are in the reference.

## Core entities

- [Customer](../../guide/entities/customer.md) — 11 column(s)
- [Rental](../../guide/entities/rental.md) — 8 column(s)
- [Payment](../../guide/entities/payment.md) — 7 column(s)
- [Film](../../guide/entities/film.md) — 15 column(s)
- [Address](../../guide/entities/address.md) — 8 column(s)
- [Store](../../guide/entities/store.md) — 4 column(s)
- [Staff](../../guide/entities/staff.md) — 11 column(s)
- [Inventory](../../guide/entities/inventory.md) — 4 column(s)
- [City](../../guide/entities/city.md) — 4 column(s)
- [Actor](../../guide/entities/actor.md) — 4 column(s)
- [Country](../../guide/entities/country.md) — 3 column(s)
- [Category](../../guide/entities/category.md) — 3 column(s)
- [Language](../../guide/entities/language.md) — 3 column(s)

```mermaid
flowchart LR
  CUSTOMER["Customer"]
  RENTAL["Rental"]
  PAYMENT["Payment"]
  FILM["Film"]
  ADDRESS["Address"]
  STORE["Store"]
  STAFF["Staff"]
  INVENTORY["Inventory"]
  CITY["City"]
  ADDRESS --> CUSTOMER
  ADDRESS --> STAFF
  ADDRESS --> STORE
  CITY --> ADDRESS
  CUSTOMER --> RENTAL
  FILM --> INVENTORY
  INVENTORY --> RENTAL
  STAFF --> RENTAL
  STORE --> CUSTOMER
  STORE --> INVENTORY
  STORE --> STAFF
```

An arrow points from a record to the records that refer to it.

## Other tables (tier 2 and 3)

The area's every table, with its columns and keys: [Other tables](../../source/data-model/other/index.md).
