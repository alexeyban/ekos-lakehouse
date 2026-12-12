---
title: "Integration patterns"
order: 23
ekos_generated: true
doc_id: DA-INT
purpose: "The load patterns in use, with delivery guarantees, rerun behaviour and deleted-row handling."
owner: "Data Architect"
status: generated
version: 1.1c0f18
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Integration patterns

Only the patterns this project uses, with the tables that use each.

| Pattern | Tables | Delivery guarantee | Error handling | Rerun | Hard-deleted rows |
|---|---|---|---|---|---|
| Full refresh | 14: `public.actor`, `public.address`, `public.category`, `public.city`, `public.country`, `public.film`, `public.film_actor`, `public.film_category`, `public.film_embedding`, `public.inventory`, `public.language`, `public.payment` and 2 more | exactly the source as of the run: the table is replaced in one Iceberg commit | a failed statement leaves the previous copy in place | a rerun replaces the table again: idempotent | a row deleted in the source is gone after the next run |
| Incremental (watermark) | 2: `public.customer`, `public.rental` | at least once: rows changed at or after the highest loaded watermark are appended (`>=`), so a boundary row may arrive twice; silver keeps the latest row per key | a failed insert commits nothing; the watermark does not move | a rerun appends the same rows again; silver deduplicates them | not seen by the watermark: found by the key-set diff where enabled, else kept until a reload |
| Delete detection (key-set diff) | 2: `public.customer`, `public.rental` | each key missing from the source becomes a tombstone row (`_ekos_op = 'delete'`) | a run that would delete more than the guard allows stops and waits for a person | a rerun finds no new missing key | the tombstone removes the row from silver; bronze keeps the history |
