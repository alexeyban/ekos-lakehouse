---
title: "Business rules"
order: 12
ekos_generated: true
doc_id: PR-BR
purpose: "Rules with business meaning, where each is implemented and where it is checked."
owner: "Business Analyst"
status: generated
version: 2.35ed61
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Business rules

Rules with business meaning: the definitions of mart dimensions and measures, mart filters, glossary terms the marts use, assumptions taken from application code and tests that carry a description. Each states where it is implemented and where it is checked. Constraints the systems enforce are on [requirements and implemented constraints](../business/requirements.md).

| ID | Rule | Kind | Implemented in | Evidence |
|---|---|---|---|---|
| BR-001 | **rental**: One loan of one inventory item to one customer. | glossary term | used by `gold__rentals_by_customer_month` | `lakehouse-docs.toml` glossary |
| BR-002 | **revenue**: The sum of payments received, by payment date. | glossary term | used by `gold__revenue_by_customer_month` | `lakehouse-docs.toml` glossary |
| BR-003 | `rentals_by_customer_month.customer` is customer.customer_id. | mart dimension | `gold__rentals_by_customer_month`.`customer`: `"customer"."customer_id"` | mart definition `marts/rentals_by_customer_month.md` |
| BR-004 | `rentals_by_customer_month.customer_email` is customer.email. | mart dimension | `gold__rentals_by_customer_month`.`customer_email`: `"customer"."email"` | mart definition `marts/rentals_by_customer_month.md` |
| BR-005 | `rentals_by_customer_month` counts only rows where `rental.return_date is not null`. | mart filter | `where` of `gold__rentals_by_customer_month` | mart definition `marts/rentals_by_customer_month.md` |
| BR-006 | `rentals_by_customer_month.month` is month of rental.rental_date. | mart dimension | `gold__rentals_by_customer_month`.`month`: `DATE_TRUNC('MONTH', "rental"."rental_date")` | mart definition `marts/rentals_by_customer_month.md` |
| BR-007 | `rentals_by_customer_month.rentals` is count of rental.rental_id. | mart measure | `gold__rentals_by_customer_month`.`rentals`: `COUNT("rental"."rental_id")` | mart definition `marts/rentals_by_customer_month.md` |
| BR-008 | `revenue_by_customer_month.customer` is payment.customer_id. | mart dimension | `gold__revenue_by_customer_month`.`customer`: `"payment"."customer_id"` | mart definition `marts/revenue_by_customer_month.md` |
| BR-009 | `revenue_by_customer_month.month` is month of payment.payment_date. | mart dimension | `gold__revenue_by_customer_month`.`month`: `DATE_TRUNC('MONTH', "payment"."payment_date")` | mart definition `marts/revenue_by_customer_month.md` |
| BR-010 | `revenue_by_customer_month.payments` is count of payment.payment_id. | mart measure | `gold__revenue_by_customer_month`.`payments`: `COUNT("payment"."payment_id")` | mart definition `marts/revenue_by_customer_month.md` |
| BR-011 | `revenue_by_customer_month.revenue` is sum of payment.amount. | mart measure | `gold__revenue_by_customer_month`.`revenue`: `SUM("payment"."amount")` | mart definition `marts/revenue_by_customer_month.md` |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="business-rules-notes" -->
<!-- Rules only people know: exceptions, the reason behind a rule, who decides changes. -->
<!-- /ekos:manual -->
