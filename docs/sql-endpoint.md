# The SQL endpoint

`ekos-lake serve` gives the lakehouse's tables, read-only, to anything that speaks PostgreSQL: `psql`, Superset,
DBeaver, Metabase, Grafana, SQLAlchemy, JDBC. It is part of the native engine (EKOS RFC 0308, 0311).

```toml
# lake.toml, beside [catalog] and [storage]
[endpoint]
listen = "0.0.0.0:5433"        # 127.0.0.1:5433 when left out
tls-cert = "server.pem"        # needed unless it listens on the loopback address
tls-key = "server.key"
refresh-secs = 300             # how often the list of tables and columns is read again
max-connections = 64

[endpoint.roles.bi]
schemas = ["silver_*", "gold"] # `*` only at the end; the others do not exist for this role
memory-limit-mb = 1024         # shared by the role's running queries
query-timeout-secs = 300
max-queries = 4                # the next one waits

[[endpoint.users]]
name = "superset"
role = "bi"
password-env = "EKOS_LAKE_SUPERSET_PASSWORD"
```

```sh
ekos-lake --config lake.toml serve      # prints {"listening":"…","tables":N}
psql "host=… port=5433 user=superset dbname=iceberg sslmode=verify-full sslrootcert=ca.pem"
# Superset: postgresql+psycopg2://superset:…@host:5433/iceberg?sslmode=require
```

- **Give a BI role silver and gold, not bronze.** Masked columns are masked in silver; bronze has them as they came.
- The database is `iceberg`, for every user. There is no default user, and it does not start without one.
- Only queries run. `SET search_path`, `SET statement_timeout` (not above the role's) and the settings drivers send are
  taken, for that client alone.
- `EKOS_LAKE_LOG=info` logs each sign-in and each query's user, rows and time. Never the statement.

## Where an answer is not PostgreSQL's

| | Here |
|---|---|
| Text order and `<` | by bytes, as the `C` collation; `'a' < 'B'` is false |
| An enum column | is text: its labels sort by name |
| Time zones | the session is in UTC; `AT TIME ZONE` works, `SET TIME ZONE` takes UTC only |
| `numeric` without a scale | ten digits after the point |
| Division of a `numeric` | at least sixteen digits after the point, rounded |
| A `uuid` column | is text, and is compared as text |
| Not there, with an error | `to_char` of a number, `age`, `mode`, `percentile_disc`, JSON functions, named cursors, `generate_series` in the select list |
| A row's subquery that is not an aggregate | an error, where PostgreSQL takes it if there is one row |

`tools/endpoint/ask.py` asks both the same 160 questions over Pagila and fails on a difference that is not listed.
