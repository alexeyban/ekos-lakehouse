---
title: "Logical model — OTHER"
order: 1
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-LOG
purpose: "Entities, attributes, relationships and cardinality of the source, independent of the engine."
owner: "Data Architect"
status: generated
version: 2.b55acc
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Logical model — OTHER

Entities of area **OTHER** with their attributes and relationships, independent of the engine: a logical type instead of the engine's, no indexes. The columns every table carries are on the [logical model](../../source/logical-model.md) page, not repeated here.

```mermaid
erDiagram
  ACTOR {
    identifier actor_id PK
    text first_name
    text last_name
    timestamp last_update
  }
  ADDRESS {
    identifier address_id PK
    text address
    text address2
    text district
    identifier city_id FK
    text postal_code
    text phone
    timestamp last_update
  }
  CATEGORY {
    identifier category_id PK
    text name
    timestamp last_update
  }
  CITY {
    identifier city_id PK
    text city
    identifier country_id FK
    timestamp last_update
  }
  COUNTRY {
    identifier country_id PK
    text country
    timestamp last_update
  }
  CUSTOMER {
    identifier customer_id PK
    identifier store_id FK
    text first_name
    text last_name
    text email
    identifier address_id FK
    other activebool
    date create_date
    timestamp last_update
    number active
  }
  FILM {
    identifier film_id PK
    text title
    text description
    other release_year
    identifier language_id FK
    identifier original_language_id FK
    number rental_duration
    number rental_rate
    number length
    amount replacement_cost
    code rating
    timestamp last_update
    text special_features
    other fulltext
    number length_hours
  }
  INVENTORY {
    identifier inventory_id PK
    identifier film_id FK
    identifier store_id FK
    timestamp last_update
  }
  LANGUAGE {
    identifier language_id PK
    text name
    timestamp last_update
  }
  PAYMENT {
    identifier payment_id PK
    identifier payment_date PK
  }
  RENTAL {
    identifier rental_id PK
    timestamp rental_date
    identifier inventory_id FK
    timestamp return_date
    timestamp last_update
  }
  STAFF {
    identifier staff_id PK
    text first_name
    text last_name
    identifier address_id FK
    text email
    identifier store_id FK
    other active
    text username
    text password
    timestamp last_update
    other picture
  }
  STORE {
    identifier store_id PK
    identifier manager_staff_id
    identifier address_id FK
    timestamp last_update
  }
  CITY ||--o{ ADDRESS : "CITY_ID"
  COUNTRY ||--o{ CITY : "COUNTRY_ID"
  ADDRESS ||--o{ CUSTOMER : "ADDRESS_ID"
  STORE ||--o{ CUSTOMER : "STORE_ID"
  LANGUAGE |o--o{ FILM : "ORIGINAL_LANGUAGE_ID"
  LANGUAGE ||--o{ FILM : "LANGUAGE_ID"
  FILM ||--o{ INVENTORY : "FILM_ID"
  STORE ||--o{ INVENTORY : "STORE_ID"
  CUSTOMER ||--o{ RENTAL : "CUSTOMER_ID"
  INVENTORY ||--o{ RENTAL : "INVENTORY_ID"
  STAFF ||--o{ RENTAL : "STAFF_ID"
  ADDRESS ||--o{ STAFF : "ADDRESS_ID"
  STORE ||--o{ STAFF : "STORE_ID"
  ADDRESS ||--o{ STORE : "ADDRESS_ID"
```

**Coded columns** (their values and meanings are on the table page): [FILM.rating](../../source/data-model/other/film.md#codes).
