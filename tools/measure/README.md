# Measuring the two profiles

P4.23 of EKOS RFC 0308: the `trino` and the `native` profile on one host, on the estates of `tools/equivalence`.

| File | What |
|---|---|
| `sample.py` | runs a command; wall time, the summed memory of named containers and of the command's own processes every half second (what `docker stats` shows: `memory.current` less `inactive_file`), their CPU time. `--idle 120` with no command |
| `latency.py` | each query of a file once to warm and five times timed, through Trino's HTTP API or the PostgreSQL protocol endpoint; median and fastest |
| `dashboard.sql` | dashboard-style queries over silver, in SQL both doors read |
| `tpch.sql` | TPC-H's 22 queries, with their default values; Q15's view as a CTE |

What was measured, how, and the numbers are in `devlogs/devlog_75.md`. Rules kept:

- Each profile was measured with the other's services stopped. Polaris was not: the sandbox keeps its catalog in memory,
  and a stopped Polaris forgets every table (its memory counts toward the trino profile all the same).
- The source databases (PostgreSQL, MySQL) are counted in neither.
- TPC-H data comes from Trino's `tpch` connector, cast to `decimal(15,2)` as the specification types prices: with
  `double`, Q15 compares two sums of floating-point values that a parallel engine adds in different orders. Both
  engines read the same Iceberg files. A check of the setup, not a benchmark result.
