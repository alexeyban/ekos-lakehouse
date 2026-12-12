---
title: "Data ownership"
order: 74
ekos_generated: true
doc_id: GOV-OWN
purpose: "Responsible, accountable, consulted and informed per functional area and dataset."
owner: "Data Owner"
status: generated
version: 2.53569e
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Data ownership

Responsible, Accountable, Consulted and Informed per functional area and dataset, from `[[owners]]` in `lakehouse-docs.toml`: `scope` limits a person to an area or a dataset glob (empty: everything), `raci` gives their letters. Without `raci`, a *Data owner* is Accountable and a *Technical owner* Responsible.

**Datasets without an accountable owner: 18 of 18.**

| Area or dataset | Kind |
|---|---|
| `public` | functional area (source) |
| [public__actor](../target/silver/tables/public__actor.md) | dataset (silver) |
| [public__address](../target/silver/tables/public__address.md) | dataset (silver) |
| [public__category](../target/silver/tables/public__category.md) | dataset (silver) |
| [public__city](../target/silver/tables/public__city.md) | dataset (silver) |
| [public__country](../target/silver/tables/public__country.md) | dataset (silver) |
| [public__customer](../target/silver/tables/public__customer.md) | dataset (silver) |
| [public__film](../target/silver/tables/public__film.md) | dataset (silver) |
| [public__film_actor](../target/silver/tables/public__film_actor.md) | dataset (silver) |
| [public__film_category](../target/silver/tables/public__film_category.md) | dataset (silver) |
| [public__film_embedding](../target/silver/tables/public__film_embedding.md) | dataset (silver) |
| [public__inventory](../target/silver/tables/public__inventory.md) | dataset (silver) |
| [public__language](../target/silver/tables/public__language.md) | dataset (silver) |
| [public__payment](../target/silver/tables/public__payment.md) | dataset (silver) |
| [public__rental](../target/silver/tables/public__rental.md) | dataset (silver) |
| [public__staff](../target/silver/tables/public__staff.md) | dataset (silver) |
| [public__store](../target/silver/tables/public__store.md) | dataset (silver) |
| [gold__rentals_by_customer_month](../target/gold/marts/rentals_by_customer_month.md) | dataset (gold) |
| [gold__revenue_by_customer_month](../target/gold/marts/revenue_by_customer_month.md) | dataset (gold) |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="raci-other" -->
<!-- People and teams consulted or informed that are not in `[[owners]]`. -->
<!-- /ekos:manual -->
