---
title: "What needs attention"
order: 2
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.a5f315
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# What needs attention

What needs a person: disagreements between sources ranked by what they touch, personal data not yet masked, sign-offs still missing and sections waiting to be written.

## Conflicts between sources

None open.


## Personal data

5 core entities have columns named like personal data: Customer (4), Address (5), Store (1), Staff (5), Actor (2). Each entity page's *Watch out* lists them; the lakehouse masks only the columns a person approves.

## Sign-offs

6 review subject(s) are not signed off: scope (71 item(s), not signed), pii (17 item(s), not signed), conflicts (0 item(s), not signed), identity (0 item(s), not signed), write-behaviour (71 item(s), not signed), glossary (0 item(s), not signed). Until they are, what they decide is a proposal (`ekos review show <subject>`).

## Sections waiting for a person

160 section(s) on 145 page(s) wait for a person — business meaning, owners, reasons. Each waits at the end of its page; write between its markers and the next generation moves it into place.

| section of the tree | pages | sections |
|---|---|---|
| `architecture/` | 18 | 31 |
| `business/` | 3 | 4 |
| `governance/` | 5 | 5 |
| `guide/` | 16 | 16 |
| `index.md/` | 1 | 1 |
| `operations/` | 9 | 10 |
| `quality/` | 1 | 1 |
| `source/` | 72 | 72 |
| `target/` | 20 | 20 |

