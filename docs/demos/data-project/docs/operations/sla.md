---
title: "SLAs and data contracts"
order: 82
ekos_generated: true
doc_id: SA-NFR
purpose: "ISO/IEC 25010 characteristics with their target and what is measured."
owner: "Solution Architect"
status: generated
version: 2.e212bf
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# SLAs and data contracts

## Data contracts (generated)

What each silver table guarantees to its consumers, derived from the source constraints it is tested against. A change that would break a contract arrives as a proposal, not as a silent change. Every contract has this form (EKOS RFC 0298 R5: said once; each table's own values are below and its tests on its page):

```yaml
relation: <silver table>
source: <source table>
grain: <its key, or every source row>
refresh: 0 * * * * (<load mode>)
not_null: <columns tested not null>
references: <relationships tests>
accepted_values: <value lists, with labels>
schema_change_policy: additive changes automatic; breaking changes by approved proposal
```

| Silver table | Source | Grain | Refresh | Not null | References | Value lists |
|---|---|---|---|---|---|---|
| [public__actor](../target/silver/tables/public__actor.md) | public.actor | actor_id | full | 4 | 0 | 0 |
| [public__address](../target/silver/tables/public__address.md) | public.address | address_id | full | 6 | 1 | 0 |
| [public__category](../target/silver/tables/public__category.md) | public.category | category_id | full | 3 | 0 | 0 |
| [public__city](../target/silver/tables/public__city.md) | public.city | city_id | full | 4 | 1 | 0 |
| [public__country](../target/silver/tables/public__country.md) | public.country | country_id | full | 3 | 0 | 0 |
| [public__customer](../target/silver/tables/public__customer.md) | public.customer | customer_id | incremental | 8 | 2 | 0 |
| [public__film](../target/silver/tables/public__film.md) | public.film | film_id | full | 8 | 2 | 1 |
| [public__film_actor](../target/silver/tables/public__film_actor.md) | public.film_actor | actor_id, film_id | full | 3 | 2 | 0 |
| [public__film_category](../target/silver/tables/public__film_category.md) | public.film_category | film_id, category_id | full | 3 | 2 | 0 |
| [public__film_embedding](../target/silver/tables/public__film_embedding.md) | public.film_embedding | film_id | full | 3 | 1 | 0 |
| [public__inventory](../target/silver/tables/public__inventory.md) | public.inventory | inventory_id | full | 4 | 2 | 0 |
| [public__language](../target/silver/tables/public__language.md) | public.language | language_id | full | 3 | 0 | 0 |
| [public__payment](../target/silver/tables/public__payment.md) | public.payment | payment_date, payment_id | full | 7 | 0 | 0 |
| [public__rental](../target/silver/tables/public__rental.md) | public.rental | rental_id | incremental | 7 | 3 | 0 |
| [public__staff](../target/silver/tables/public__staff.md) | public.staff | staff_id | full | 8 | 2 | 0 |
| [public__store](../target/silver/tables/public__store.md) | public.store | store_id | full | 4 | 1 | 0 |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="sla" -->
<!-- Freshness targets per layer, availability window, support hours, RPO/RTO (Iceberg snapshots retain history until expiry). -->
<!-- /ekos:manual -->
