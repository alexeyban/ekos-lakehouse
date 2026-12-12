---
title: "Requirements and implemented constraints"
order: 13
ekos_generated: true
doc_id: BUS-REQ
purpose: "Stated requirements (REQ) and the constraints the systems already enforce (CON)."
owner: "Business Analyst"
status: generated
version: 2.9d50b0
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# Requirements and implemented constraints

**Implemented constraints. No stated requirements were provided.** Add them in this format:

```yaml
# <pipeline>/docs/requirements.yaml (or `requirements = [...]` in lakehouse-docs.toml)
requirements:
  - id: REQ-001              # optional: kept when free, else the next number
    title: Monthly revenue per customer
    text: Finance needs revenue per customer and month, net of refunds.
    source: Retention team brief, 2026-10
    implemented_by: [rentals_by_customer_month.revenue]
```
A mart can also state `implements: [REQ-001]` in its front matter.

## Implemented constraints

What the source and the pipeline enforce, with where each is checked and the last result.

| Kind | Constraints | Ids | Enforced by |
|---|---|---|---|
| foreign key | 19 | CON-051 to CON-070 | foreign key of `public.address`<br>foreign key of `public.city`<br>foreign key of `public.customer` |
| load mode | 16 | CON-003 to CON-018 | bronze loader, plan decision for `public.actor`<br>bronze loader, plan decision for `public.address`<br>bronze loader, plan decision for `public.category` |
| not null | 16 | CON-019 to CON-034 | NOT NULL columns of `public.actor`<br>NOT NULL columns of `public.address`<br>NOT NULL columns of `public.category` |
| primary key | 16 | CON-035 to CON-050 | source primary key of `public.actor`<br>source primary key of `public.address`<br>source primary key of `public.category` |

Each of these is listed with its columns and last result on the [transformation specification](../target/transformations/index.md) of the table it constrains; `_model/requirements.yaml` holds every one.

| ID | Constraint | Kind | Enforced by | Checked by | Evidence |
|---|---|---|---|---|---|
| CON-001 | `gold.rentals_by_customer_month` has one row per `customer`, `month`. | grain | mart definition `marts/rentals_by_customer_month.md` (grain) | unique combination (customer, month) on `gold__rentals_by_customer_month`: not run |  |
| CON-002 | `gold.revenue_by_customer_month` has one row per `customer`, `month`. | grain | mart definition `marts/revenue_by_customer_month.md` (grain) | unique combination (customer, month) on `gold__revenue_by_customer_month`: not run |  |
| CON-057 | `public__film`.`rating` takes only the values `G`, `PG`, `PG-13`, `R`, `NC-17` (label unknown). | allowed values | allowed values of `public.film` | accepted values `G`, `PG`, `PG-13`, `R`, `NC-17` (label unknown) on `public__film`: not run | the labels of enum type mpaa_rating |
