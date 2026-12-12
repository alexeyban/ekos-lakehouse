---
title: "Glossary"
order: 0
ekos_generated: true
doc_id: BUS-GLOSS
purpose: "Business terms, from the source application model and the target marts, and where each is implemented."
owner: "Data Steward"
status: generated
version: 2.7fccb2
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Glossary

## Terms of the data product

Business terms, where each is defined and how it is implemented. A term used in a gold mart must resolve to a silver column or a confirmed concept (RFC 0195); unresolved terms are asked back to the author, never guessed.

| Term | Definition | Defined in | Implemented as |
|---|---|---|---|
| **rental** | One loan of one inventory item to one customer. | glossary (lakehouse-docs.toml) |  |
| **revenue** | The sum of payments received, by payment date. | glossary (lakehouse-docs.toml) |  |
| **customer** (dimension) | customer.customer_id | mart [rentals_by_customer_month](../target/gold/marts/rentals_by_customer_month.md) | `column 'customer.customer_id'` |
| **customer_email** (dimension) | customer.email | mart [rentals_by_customer_month](../target/gold/marts/rentals_by_customer_month.md) | `column 'customer.email'` |
| **month** (dimension) | month of rental.rental_date | mart [rentals_by_customer_month](../target/gold/marts/rentals_by_customer_month.md) | `'rental.rental_date' truncated to the month` |
| **rentals** (measure) | count of rental.rental_id | mart [rentals_by_customer_month](../target/gold/marts/rentals_by_customer_month.md) | `count over 'rental.rental_id'` |
| **customer** (dimension) | payment.customer_id | mart [revenue_by_customer_month](../target/gold/marts/revenue_by_customer_month.md) | `column 'payment.customer_id'` |
| **month** (dimension) | month of payment.payment_date | mart [revenue_by_customer_month](../target/gold/marts/revenue_by_customer_month.md) | `'payment.payment_date' truncated to the month` |
| **payments** (measure) | count of payment.payment_id | mart [revenue_by_customer_month](../target/gold/marts/revenue_by_customer_month.md) | `count over 'payment.payment_id'` |
| **revenue** (measure) | sum of payment.amount | mart [revenue_by_customer_month](../target/gold/marts/revenue_by_customer_month.md) | `sum over 'payment.amount'` |

## Terms of the source application

0 business term(s) from the application model's column names, each with the columns it names and the code that states it.

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="glossary-extra" -->
<!-- Terms the business uses that are not yet in a mart description. -->
<!-- /ekos:manual -->
