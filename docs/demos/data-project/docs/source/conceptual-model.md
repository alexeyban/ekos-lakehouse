---
title: "Source conceptual data model"
order: 5
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-CON
purpose: "Business entities of the source and how they relate, without attributes or keys."
owner: "Data Architect"
status: generated
version: 1.e4a5f4
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Source conceptual data model

The business entities of the source and how they relate: no attributes, no keys. Built from the in-scope tables of the scope review and their declared foreign keys.

|  | count |
|---|---|
| entities | 71 |
| relationships | 36 |
| line tables folded into their header | 0 |

## How the entities were chosen

- Tables the scope review classes as *translation*, *log*, *config*, *transient* are not entities.
- A line table (`<HEADER>LINE` or `<HEADER>_LINE`) with a foreign key to its header is part of the header's entity.
- Foreign keys between two entities are one relationship, named after the key column's business name (else the column).

## Functional areas

71 entities are drawn per functional area; this overview shows how many relationships run between areas.

```mermaid
flowchart LR
  area_FILM["FILM"]
  area_OTHER["OTHER"]
  area_PAYMENT["PAYMENT"]
  area_OTHER -->|5| area_FILM
  area_OTHER -->|18| area_PAYMENT
```

### FILM

```mermaid
erDiagram
  FILM_ACTOR {
  }
  FILM_CATEGORY {
  }
  FILM_EMBEDDING {
  }
```

### OTHER

```mermaid
erDiagram
  ADDRESS ||--o{ CUSTOMER : "ADDRESS_ID"
  ADDRESS ||--o{ STAFF : "ADDRESS_ID"
  ADDRESS ||--o{ STORE : "ADDRESS_ID"
  CITY ||--o{ ADDRESS : "CITY_ID"
  COUNTRY ||--o{ CITY : "COUNTRY_ID"
  CUSTOMER ||--o{ RENTAL : "CUSTOMER_ID"
  FILM ||--o{ INVENTORY : "FILM_ID"
  INVENTORY ||--o{ RENTAL : "INVENTORY_ID"
  LANGUAGE ||--o{ FILM : "LANGUAGE_ID, ORIGINAL_LANGUAGE_ID"
  STAFF ||--o{ RENTAL : "STAFF_ID"
  STORE ||--o{ CUSTOMER : "STORE_ID"
  STORE ||--o{ INVENTORY : "STORE_ID"
  STORE ||--o{ STAFF : "STORE_ID"
  ACTOR {
  }
  CATEGORY {
  }
  PAYMENT {
  }
```

### PAYMENT

```mermaid
erDiagram
  PAYMENT_P2022_01 {
  }
  PAYMENT_P2022_02 {
  }
  PAYMENT_P2022_03 {
  }
  PAYMENT_P2022_04 {
  }
  PAYMENT_P2022_05 {
  }
  PAYMENT_P2022_06 {
  }
  PAYMENT_P2022_07 {
  }
  PAYMENT_P2022_08 {
  }
  PAYMENT_P2022_09 {
  }
  PAYMENT_P2022_10 {
  }
  PAYMENT_P2022_11 {
  }
  PAYMENT_P2022_12 {
  }
  PAYMENT_P2023_01 {
  }
  PAYMENT_P2023_02 {
  }
  PAYMENT_P2023_03 {
  }
  PAYMENT_P2023_04 {
  }
  PAYMENT_P2023_05 {
  }
  PAYMENT_P2023_06 {
  }
  PAYMENT_P2023_07 {
  }
  PAYMENT_P2023_08 {
  }
  PAYMENT_P2023_09 {
  }
  PAYMENT_P2023_10 {
  }
  PAYMENT_P2023_11 {
  }
  PAYMENT_P2023_12 {
  }
  PAYMENT_P2024_01 {
  }
  PAYMENT_P2024_02 {
  }
  PAYMENT_P2024_03 {
  }
  PAYMENT_P2024_04 {
  }
  PAYMENT_P2024_05 {
  }
  PAYMENT_P2024_06 {
  }
  PAYMENT_P2024_07 {
  }
  PAYMENT_P2024_08 {
  }
  PAYMENT_P2024_09 {
  }
  PAYMENT_P2024_10 {
  }
  PAYMENT_P2024_11 {
  }
  PAYMENT_P2024_12 {
  }
  PAYMENT_P2025_01 {
  }
  PAYMENT_P2025_02 {
  }
  PAYMENT_P2025_03 {
  }
  PAYMENT_P2025_04 {
  }
```

15 more entit(ies) of this area are not drawn (the best connected are).
