---
title: "Logical model — FILM"
order: 1
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-LOG
purpose: "Entities, attributes, relationships and cardinality of the source, independent of the engine."
owner: "Data Architect"
status: generated
version: 2.299667
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Logical model — FILM

Entities of area **FILM** with their attributes and relationships, independent of the engine: a logical type instead of the engine's, no indexes. The columns every table carries are on the [logical model](../../source/logical-model.md) page, not repeated here.

```mermaid
erDiagram
  FILM_ACTOR {
    identifier actor_id PK, FK
    identifier film_id PK, FK
    timestamp last_update
  }
  FILM_CATEGORY {
    identifier film_id PK, FK
    identifier category_id PK, FK
    timestamp last_update
  }
  FILM_EMBEDDING {
    identifier film_id PK, FK
    other embedding
    timestamp last_update
  }
```
