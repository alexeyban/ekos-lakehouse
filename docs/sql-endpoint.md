# The SQL endpoint

`ekos-lake serve` gives the lakehouse's tables, read-only, to anything that speaks PostgreSQL: `psql`, Superset,
DBeaver, Metabase, Grafana, SQLAlchemy, JDBC. It is part of the native engine (EKOS RFC 0308, 0311).

```toml
# lake.toml, beside [catalog] and [storage]
[endpoint]
listen = "0.0.0.0:5433"        # 127.0.0.1:5433 when left out
flight-listen = "0.0.0.0:5434" # Arrow Flight SQL too, for the same users; not there when left out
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

## Policies: row filters and column masks (EKOS RFC 0318)

```toml
[endpoint]
policies = ".ekos/lakehouse/endpoint-policies.json"   # from `lakehouse policies compile`
```

`lakehouse policies compile` reads the catalog's **approved, unexpired** policies (EKOS `ekos govern policy …`, two
people: an owner writes, another approves) with its labels, and writes the file the endpoint reads. Name each role
after the group a policy grants to (`to: { group: analysts }` → `[endpoint.roles.analysts]`).

- **Rows.** A table a role holds a grant on shows the rows any of its grants admits (`row_filter`, OR-ed); a grant
  without a filter shows them all.
- **Columns.** Once a policy file is set, a **labelled column is `null` for every role** unless a grant names the
  column, or one of its labels, with a kinder mask: `hash` (SHA-256 in hex), `partial` (the first two characters and
  `***`), `none` (in clear). A missing value stays missing.
- **Where.** The mask replaces the column inside the scan, before any join, aggregate or filter sees it: a `WHERE` on
  the clear value matches nothing.
- **Changes.** The file is read again with the table list (`refresh-secs`); one that does not parse leaves the last
  good one in force. A file that cannot be read stops the start.
- **Superset** reads the endpoint as the person's role through `ekos_superset.endpoint` (`DB_CONNECTION_MUTATOR`),
  and `lakehouse dashboards access` keeps its `ekos:<group>` roles. See EKOS `docs/deployment.md`.
- **Not yet:** `min_group_size`, an audit fact per access decision, the gold publication check.

## Arrow Flight SQL

The same users, roles, SQL and limits, with the rows in Arrow's form: ADBC (Python, R, Go) and the Flight SQL JDBC driver.

```python
import adbc_driver_flightsql.dbapi as flight
c = flight.connect("grpc+tls://host:5434", db_kwargs={"username": "superset", "password": "…"}, autocommit=True)
c.cursor().execute("SELECT * FROM silver_erp.orders").fetch_arrow_table()
```

One query at a time, with parameters (`$1` or `?`). There is no `SET`, so a table is named with its schema. Updates,
ingestion and Substrait plans are refused. A sign-in is good for eight hours, or until the server starts again.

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
