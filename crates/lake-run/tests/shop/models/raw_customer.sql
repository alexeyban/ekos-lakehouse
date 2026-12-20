-- What the source holds at each step. 4 goes at step 3 and is back at step 4, unchanged; one key is null.
select id, region, name, amount, updated_at
from (
    values
        (1, 1, 'n', 'Ann', cast(10.50 as decimal(10, 2)), timestamp '2024-01-01 00:00:00'),
        (1, 2, 'n', 'Bob', cast(20.00 as decimal(10, 2)), timestamp '2024-01-01 00:00:00'),
        (1, 3, 's', cast(null as varchar), cast(30.00 as decimal(10, 2)), timestamp '2024-01-01 00:00:00'),
        (1, 4, 's', 'Dan', cast(null as decimal(10, 2)), timestamp '2024-01-01 00:00:00'),
        (1, cast(null as integer), 's', 'nobody', cast(1.00 as decimal(10, 2)), timestamp '2024-01-01 00:00:00'),
        (2, 1, 'n', 'Ann', cast(11.50 as decimal(10, 2)), timestamp '2024-02-01 10:20:30.5'),
        (2, 2, 'n', 'Bob', cast(20.00 as decimal(10, 2)), timestamp '2024-01-01 00:00:00'),
        (2, 3, 's', 'Cyd', cast(30.00 as decimal(10, 2)), timestamp '2024-02-01 00:00:00'),
        (2, 4, 's', 'Dan', cast(null as decimal(10, 2)), timestamp '2024-01-01 00:00:00'),
        (2, 5, 'w', 'Eve', cast(50.00 as decimal(10, 2)), timestamp '2024-02-01 00:00:00'),
        (2, cast(null as integer), 's', 'nobody', cast(1.00 as decimal(10, 2)), timestamp '2024-01-01 00:00:00'),
        (3, 1, 'n', cast(null as varchar), cast(11.50 as decimal(10, 2)), timestamp '2024-03-01 00:00:00'),
        (3, 2, 'n', 'Bob', cast(20.00 as decimal(10, 2)), timestamp '2024-01-01 00:00:00'),
        (3, 3, 's', 'Cyd', cast(30.00 as decimal(10, 2)), timestamp '2024-02-01 00:00:00'),
        (3, 5, 'w', 'Eve', cast(55.00 as decimal(10, 2)), timestamp '2024-01-15 00:00:00'),
        (4, 1, 'n', 'Ann', cast(12.00 as decimal(10, 2)), timestamp '2024-04-01 00:00:00'),
        (4, 2, 'n', 'Rob', cast(20.00 as decimal(10, 2)), timestamp '2024-04-01 00:00:00'),
        (4, 4, 's', 'Dan', cast(null as decimal(10, 2)), timestamp '2024-01-01 00:00:00'),
        (4, 5, 'w', 'Eve', cast(55.00 as decimal(10, 2)), timestamp '2024-04-01 00:00:00'),
        (5, 1, 'n', 'Ann', cast(12.00 as decimal(10, 2)), timestamp '2024-04-01 00:00:00'),
        (5, 2, 'n', 'Rob', cast(20.00 as decimal(10, 2)), timestamp '2024-04-01 00:00:00'),
        (5, 4, 's', 'Dan', cast(null as decimal(10, 2)), timestamp '2024-01-01 00:00:00'),
        (5, 5, 'w', 'Eve', cast(55.00 as decimal(10, 2)), timestamp '2024-04-01 00:00:00'),
        (5, 6, 'w', 'Flo', cast(60.00 as decimal(10, 2)), timestamp '2024-05-01 00:00:00')
) as t (step, id, region, name, amount, updated_at)
where step = {{ var('step') }}
