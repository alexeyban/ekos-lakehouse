---
title: "Risk register"
order: 0
ekos_generated: true
doc_id: RISK
purpose: "Risks from findings, open questions, conflicts and failing critical rules, with their evidence."
owner: "Solution Architect"
status: generated
version: 2.37fc05
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Risk register

## Data product

> Evidence collected 2026-12-12 06:14 UTC at pipeline commit `1413423`.

Risks this data product's own evidence shows: failing Critical data-quality rules, tables whose pipeline state is failing, unverified or late, personal data not yet reviewed and refused tables. Impact is what reads the dataset downstream. Mitigation is for a person to write.

| Severity | Risk | Evidence | Impact |
|---|---|---|---|
| Medium | 17 personal-data candidates not reviewed: `public.actor.first_name`, `public.actor.last_name`, `public.address.address`, `public.address.address2`, `public.address.address_id`, `public.address.phone`, `public.address.postal_code`, `public.customer.address_id` … | [Data classification](../../governance/data-classification.md) | reach silver and gold unmasked until reviewed |

## Source application

Risks the source application's findings show: reference integrity errors and warnings, open code ↔ database conflicts, invalid database objects, Talend findings and open questions (highest priority first). Each links the page with its evidence; impact is what depends on it. Mitigation is for a person to write.

| severity | risk | evidence | impact |
|---|---|---|---|
| High | `UnresolvedReference` `if`: no compiled routine or built-in function has this name | [Findings — reference integrity](../../source/findings/index.md) | code at postgres://pagila/public/function/get_customer_balance(p_customer_id integer, p_effective_date timestamp with time zone):1 |
| High | `UnresolvedReference` `group_concat`: no compiled routine or built-in function has this name | [Findings — reference integrity](../../source/findings/index.md) | code at postgres://pagila/public/view/film_list:1 |
| High | `UnresolvedReference` `group_concat`: no compiled routine or built-in function has this name | [Findings — reference integrity](../../source/findings/index.md) | code at postgres://pagila/public/view/nicer_but_slower_film_list:1 |

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="risk-mitigations" -->
<!-- Per risk: the mitigation, its owner and the date it is due. -->
<!-- /ekos:manual -->
<!-- ekos:manual id="source-risk-mitigations" -->
<!-- Per risk: the mitigation, its owner and the date it is due. -->
<!-- /ekos:manual -->
