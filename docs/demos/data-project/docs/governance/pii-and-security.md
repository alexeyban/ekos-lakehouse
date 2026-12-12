---
title: "PII and security"
order: 72
ekos_generated: true
doc_id: GOV-PII
purpose: "Personal data found, how each column is masked and who approved it."
owner: "Data Protection Officer"
status: generated
version: 2.6907b9
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# PII and security

PII candidates come from EKOS's name classifier (RFC 0157) and are **reported, never applied**. A person approves masking per column in `[extensions.lakehouse.pii]`: `null` keeps the column without values, `hmac` replaces each value with HMAC-SHA256 under `EKOS_LH_PII_KEY` (from the environment; compiled SQL under `dbt/target/` is git-ignored).

> Bronze keeps source values unmasked. Restrict bronze namespaces to the pipeline's service identities.

Silver masking: ⚠️ not masked (all 17 rows).

| Column | Classifier | Reaches |
|---|---|---|
| `public.actor.first_name` | personname | `public__actor.first_name` |
| `public.actor.last_name` | personname | `public__actor.last_name` |
| `public.address.address_id` | postaladdress | `public__address.address_id` |
| `public.address.address` | postaladdress | `public__address.address` |
| `public.address.address2` | postaladdress | `public__address.address2` |
| `public.address.postal_code` | postaladdress | `public__address.postal_code` |
| `public.address.phone` | phone | `public__address.phone` |
| `public.customer.first_name` | personname | `public__customer.first_name` |
| `public.customer.last_name` | personname | `public__customer.last_name` |
| `public.customer.email` | email | `gold__rentals_by_customer_month.customer_email`<br>`public__customer.email` |
| `public.customer.address_id` | postaladdress | `public__customer.address_id` |
| `public.staff.first_name` | personname | `public__staff.first_name` |
| `public.staff.last_name` | personname | `public__staff.last_name` |
| `public.staff.address_id` | postaladdress | `public__staff.address_id` |
| `public.staff.email` | email | `public__staff.email` |
| `public.staff.password` | credential | `public__staff.password` |
| `public.store.address_id` | postaladdress | `public__store.address_id` |

Credentials, access and encryption are on [Security](../architecture/security.md).

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="pii-access" -->
<!-- Who can read bronze, silver and gold; how access is requested and reviewed; data retention per layer. -->
<!-- /ekos:manual -->
