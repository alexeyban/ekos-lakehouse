---
title: "Logical data flow"
order: 22
ekos_generated: true
doc_id: DA-FLOW
purpose: "Sources to bronze, silver, gold and consumers, without product names."
owner: "Data Architect"
status: generated
version: 1.bc66f1
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Logical data flow

The data flow without product names: what each stage holds and what happens between them. The same flow with its technology is on the architecture page; table by table it is on the lineage pages.

```mermaid
flowchart LR
  S[("Source systems")]
  R["Raw copy<br/>16 tables, every load kept"]
  C["Conformed entities<br/>16 tables, latest row per key"]
  M["Business marts<br/>2 marts"]
  S -- extract --> R
  R -- clean, deduplicate, mask --> C
  C -- aggregate, join --> M
```

| Stage | Holds | Made by |
|---|---|---|
| Raw copy (bronze) | every source row as loaded, with load metadata; deletions as markers | extraction, unchanged values |
| Conformed (silver) | one current row per business key; deleted rows removed; personal data masked as approved | deduplication, typing, masking |
| Business marts (gold) | measures by the dimensions people asked for | aggregation and joins, from written definitions |
