{{ config(incremental_strategy='delete+insert', unique_key=['region']) }}

select id, region, name, {{ var('step') }} as step from {{ ref('raw_customer') }} where region in ('n', 'w')
