{{ config(incremental_strategy='merge', unique_key='ID', merge_update_columns=['amount', 'step']) }}

select id, region, name, amount, {{ var('step') }} as step from {{ ref('raw_customer') }} where id is not null
