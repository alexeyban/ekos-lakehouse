---
title: "Film"
order: 5
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.f53cef
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Film

The film area groups 3 core entities described in this guide; 0 other business table(s) of the area are in the reference.

## Core entities

- [Film actor](../../guide/entities/film_actor.md) — 3 column(s)
- [Film category](../../guide/entities/film_category.md) — 3 column(s)
- [Film embedding](../../guide/entities/film_embedding.md) — 3 column(s)

```mermaid
flowchart LR
  FILM_ACTOR["Film actor"]
  FILM_CATEGORY["Film category"]
  FILM_EMBEDDING["Film embedding"]
```

An arrow points from a record to the records that refer to it.

## Other tables (tier 2 and 3)

The area's every table, with its columns and keys: [Film](../../source/data-model/film/index.md).
