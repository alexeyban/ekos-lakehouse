{% snapshot customer_names %}
{{ config(target_schema='run_shop', unique_key='id', strategy='check', check_cols=['name']) }}

select id, name, region from {{ ref('customer') }} where id is not null
{% endsnapshot %}
