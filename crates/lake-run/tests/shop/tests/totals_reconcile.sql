select t.total, c.total as other
from (select sum(total) as total from {{ ref('totals') }}) as t, (select sum(amount) as total from {{ ref('customer') }}) as c
where t.total is distinct from c.total
