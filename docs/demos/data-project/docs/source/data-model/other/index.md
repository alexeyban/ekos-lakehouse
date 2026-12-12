---
title: "Area OTHER"
order: 2
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 2.9b6807
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Area OTHER

13 table(s), 13 in scope.

```mermaid
erDiagram
  ADDRESS ||--o{ CUSTOMER : ""
  ADDRESS ||--o{ STAFF : ""
  ADDRESS ||--o{ STORE : ""
  CITY ||--o{ ADDRESS : ""
  COUNTRY ||--o{ CITY : ""
  CUSTOMER ||--o{ RENTAL : ""
  FILM ||--o{ INVENTORY : ""
  INVENTORY ||--o{ RENTAL : ""
  LANGUAGE ||--o{ FILM : ""
  STAFF ||--o{ RENTAL : ""
  STORE ||--o{ CUSTOMER : ""
  STORE ||--o{ INVENTORY : ""
  STORE ||--o{ STAFF : ""
  ACTOR {
  }
  CATEGORY {
  }
  PAYMENT {
  }
```

class: business (all 13 rows).

scope: in (all 13 rows).

| table | rows |
|---|---|
| [ACTOR](../../../source/data-model/other/actor.md) | 200 |
| [ADDRESS](../../../source/data-model/other/address.md) | 1003 |
| [CATEGORY](../../../source/data-model/other/category.md) | 16 |
| [CITY](../../../source/data-model/other/city.md) | 600 |
| [COUNTRY](../../../source/data-model/other/country.md) | 109 |
| [CUSTOMER](../../../source/data-model/other/customer.md) | 999 |
| [FILM](../../../source/data-model/other/film.md) | 1000 |
| [INVENTORY](../../../source/data-model/other/inventory.md) | 4581 |
| [LANGUAGE](../../../source/data-model/other/language.md) | 6 |
| [PAYMENT](../../../source/data-model/other/payment.md) | 51061 |
| [RENTAL](../../../source/data-model/other/rental.md) | 51805 |
| [STAFF](../../../source/data-model/other/staff.md) | 1500 |
| [STORE](../../../source/data-model/other/store.md) | 500 |
