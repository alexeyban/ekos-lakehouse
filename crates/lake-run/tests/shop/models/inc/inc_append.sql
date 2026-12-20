{{ config(unique_key='id') }}

select id, name, {{ var('step') }} as step from {{ ref('raw_customer') }}
{% if is_incremental() %}where updated_at > (select max(updated_at) from {{ ref('raw_customer') }}) - interval '40' day{% endif %}

