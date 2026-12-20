{{ config(materialized='table', alias='Totals') }}

select region, sum(amount) as total, count(*) as n
from {{ ref('customer') }}
group by region
