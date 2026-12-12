---
title: "Guide"
order: 1
ekos_generated: true
ekos_estate_version: 5
doc_id: GUIDE
purpose: "Where a reader starts by what they came to do, the core entities, the questions the marts answer and what needs a person."
owner: "Data Architect"
status: generated
version: 2.fb3ffb
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Guide

Start here: this guide explains the data for people, by what you came to do. The reference behind it holds every table, column and rule.

## If you analyse the data

- [The questions the marts answer](../guide/questions.md)
- Core entities: [Customer](../guide/entities/customer.md), [Rental](../guide/entities/rental.md), [Payment](../guide/entities/payment.md), [Film](../guide/entities/film.md), [Address](../guide/entities/address.md), [Store](../guide/entities/store.md), [Staff](../guide/entities/staff.md), [Inventory](../guide/entities/inventory.md)
- How documents flow: [Document flow 1](../guide/processes/document-flow-1.md)
- [Code values and their meanings](../source/data-dictionary.md)

## If you join the engineering team

- [How data flows](../architecture/data-flow.md)
- [The standard silver pattern and its exceptions](../lineage/stm/bronze-to-silver.md)
- [Runbooks](../operations/runbooks/index.md)

## If you look after the data

- [What needs attention](../guide/attention.md)
- Glossary
- [Personal data and security](../governance/pii-and-security.md)

## If you review the architecture

- [Architecture](../architecture/index.md)
- [Decisions](../architecture/decisions/index.md)
- Risks
- [Why these tables are core, and what is not in the lakehouse](../source/scope.md)
- Documentation coverage
