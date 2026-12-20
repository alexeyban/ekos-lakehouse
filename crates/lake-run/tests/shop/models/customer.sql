{{ config(materialized='table') }}

select id, region, name, amount, updated_at{% if var('step') | int >= 5 %}, upper(region) as zone{% endif %}

from {{ ref('raw_customer') }}
