{{ config(incremental_strategy='merge', unique_key='id', merge_exclude_columns=['name']) }}

select id, region, name, amount, {{ var('step') }} as step from {{ ref('raw_customer') }} where id is not null
