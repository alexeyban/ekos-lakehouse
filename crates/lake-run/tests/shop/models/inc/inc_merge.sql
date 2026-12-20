{{ config(incremental_strategy='merge', unique_key=['region', 'id']) }}

select id, region, name, amount, {{ var('step') }} as step from {{ ref('raw_customer') }}
{% if is_incremental() %}where region != 's' or id is null or id in (select id from {{ this }}){% endif %}

