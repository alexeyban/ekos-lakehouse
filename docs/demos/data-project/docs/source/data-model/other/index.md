---
title: "Area OTHER"
order: 2
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.9f3fce
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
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

| table | class | scope | rows | description |
|---|---|---|---|---|
| [ACTOR](../../../source/data-model/other/actor.md) | business | in | 200 |  |
| [ADDRESS](../../../source/data-model/other/address.md) | business | in | 1003 |  |
| [CATEGORY](../../../source/data-model/other/category.md) | business | in | 16 |  |
| [CITY](../../../source/data-model/other/city.md) | business | in | 600 |  |
| [COUNTRY](../../../source/data-model/other/country.md) | business | in | 109 |  |
| [CUSTOMER](../../../source/data-model/other/customer.md) | business | in | 999 |  |
| [FILM](../../../source/data-model/other/film.md) | business | in | 1000 |  |
| [INVENTORY](../../../source/data-model/other/inventory.md) | business | in | 4581 |  |
| [LANGUAGE](../../../source/data-model/other/language.md) | business | in | 6 |  |
| [PAYMENT](../../../source/data-model/other/payment.md) | business | in | 51061 |  |
| [RENTAL](../../../source/data-model/other/rental.md) | business | in | 51805 |  |
| [STAFF](../../../source/data-model/other/staff.md) | business | in | 1500 |  |
| [STORE](../../../source/data-model/other/store.md) | business | in | 500 |  |
