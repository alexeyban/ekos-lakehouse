---
title: "Business description"
order: 10
ekos_generated: true
doc_id: BUS-OVW
purpose: "Purpose, scope, owners, consumers and KPIs of the data product."
owner: "Data Owner"
status: generated
version: 2.fc7a77
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Business description

## Purpose

<!-- ekos:manual id="business-purpose" -->
Monthly rentals and revenue per customer for the retention and finance teams, built from the Pagila rental database.
<!-- /ekos:manual -->

## Scope

<!-- ekos:manual id="business-scope" -->
Customers, films, inventory, rentals and payments of both stores.

**Out of scope:** Staff and store operations; real-time dashboards.
<!-- /ekos:manual -->

## Source system

<!-- ekos:manual id="business-source" -->
The rental OLTP database of the store front-ends. Public sample data (PostgreSQL License).
<!-- /ekos:manual -->

The pipeline reads **16 tables** from PostgreSQL 18 (Pagila sample database) (Trino catalog `pagila`).

## Business questions answered (gold marts)

| Mart | Question | Grain | Status |
|---|---|---|---|
| [rentals_by_customer_month](../target/gold/marts/rentals_by_customer_month.md) | How many films each customer rented per month (returned rentals only). | customer, month | built |
| [revenue_by_customer_month](../target/gold/marts/revenue_by_customer_month.md) | What each customer paid per month. Used by finance for monthly revenue per customer. | customer, month | built |

### KPI definitions

| KPI | Mart | Definition (as written by the stakeholder) |
|---|---|---|
| `rentals` | rentals_by_customer_month | count of rental.rental_id |
| `payments` | revenue_by_customer_month | count of payment.payment_id |
| `revenue` | revenue_by_customer_month | sum of payment.amount |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="business-raci" -->
<!-- Data owner, data steward, technical owner, approvers of gold marts (stakeholder + data engineer, RFC 0195). -->
<!-- /ekos:manual -->
<!-- ekos:manual id="business-consumers" -->
<!-- Reports, dashboards, applications and teams that read the gold marts. -->
<!-- /ekos:manual -->
