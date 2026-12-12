---
title: "LANGUAGE"
order: 9
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-PHY
purpose: "Tables, engine types, keys and constraints of the source as the database states them."
owner: "Data Architect"
status: generated
version: 1.241b3e
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# LANGUAGE

Area [OTHER](../../../source/data-model/other/index.md) · class **business** (proposed) · read from database `pagila` (owner `public`) · 6 row(s) when profiled

## What a row is

6 row(s) when profiled.


## Columns

| column | type | key | not null | business name | references (code) | nulls | distinct |
|---|---|---|---|---|---|---|---|
| `language_id` | integer | PK | yes |  |  | 0 | 6 |
| `name` | text |  | yes |  |  | 0 | 6 |
| `last_update` | timestamp with time zone |  | yes |  |  | 0 | 6 |

*references (code)* is the table the application model's code says a column points to; *Keys and references* below lists the constraints the database declares, then the references inferred from code and data. Counts come from the profile; no value is ever shown.

## Keys and references

**Declared — references**

_None._

**Declared — referenced by**

| table | columns | on delete |
|---|---|---|
| [FILM](../../../source/data-model/other/film.md) | film.original_language_id → language.language_id | RESTRICT |
| [FILM](../../../source/data-model/other/film.md) | film.language_id → language.language_id | RESTRICT |

```mermaid
erDiagram
  LANGUAGE ||--o{ FILM : ""
```

## How it changes

- updates: **no_updated_column**
- deletes: **never_deleted_in_code**
- change log: **unknown**
- evidence: 0 citation(s)
- status: **hypothesis**

## Writers and readers

_Declared by code only: no usage statistics were read for this source, so a writer outside the code would not show here._

| actor | name | declared | observed | window |
|---|---|---|---|---|
| routine | `last_updated` | write |  |  |

## Notes

<!-- ekos:manual id="table.language.notes" -->
_Business notes about this table._
<!-- /ekos:manual -->
