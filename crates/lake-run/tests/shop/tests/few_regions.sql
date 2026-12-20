{{ config(severity='warn') }}
select region from {{ ref('totals') }} where region = 'w'
