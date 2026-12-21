# From the Trino profile to the native one

A checklist for a project that runs on Trino today. The switch keeps the approved plan and the tables; what changes is the
program that loads and builds them, the catalog if you want, and the door people query through. Background:
[native-engine.md](native-engine.md). Measured on one machine (devlog 75): iDempiere's 900 tables built in 7½ minutes
instead of about 3 hours, 0.8 GB of memory at rest instead of 3.6 GB.

## 1. Whether it is for this project yet

Stay on Trino if the project has translated Pentaho or Talend packages, Oracle columns of type `ROWID`, `UROWID` or
`XMLTYPE`, or ekos-cdc writing to an embedded catalog or to Azure or Google storage. `switch` names each of these.

## 2. A dry run

```sh
ekos-lakehouse lakehouse switch native
```

It makes the change on a clone of the pipeline repository, has `ekos-lake` read every table, and reads the source without
Trino. Nothing in the project changes. Clear what it lists **in the way**: commit or drop changes, merge or close open
proposals, rewrite SQL it cannot put into the native engine's dialect.

## 3. Where the tables will be

Either keep them where they are: the switch writes a `lake.toml` for the project's Polaris and SeaweedFS, and nothing moves.
Or give them to Lakekeeper and RustFS (or another REST catalog, an embedded one, cloud storage) before or after:

```sh
ekos-lakehouse lakehouse catalog move --to lakekeeper.toml            # which tables would go
ekos-lakehouse lakehouse catalog move --to lakekeeper.toml --apply    # names only; --copy-files for another storage
```

Stop every writer first: Dagster's runs, Trino's, ekos-cdc.

## 4. The switch

```sh
ekos-lakehouse lakehouse switch native --apply
```

One commit of the repository; `ekos.toml` says `engine = "native"`. Then:

- **Marts** are proposed again for DuckDB, from the descriptions that were approved. Review and merge them as any mart
  (`lakehouse proposals`). Until then the marts Trino built stay as they were, with no new rows.
- **ekos-cdc**: stop `lakehouse cdc run` and start it again. Its offsets are kept; it writes where `lake.toml` says.
- **Dagster**: give its container `ekos-lake` (`EKOS_LAKE_BIN`) and the variables `lake.toml` names, and
  `EKOS_LH_DAGSTER_MEMORY=3g`. The asset keys stay, so their history goes on.

## 5. The first run, and how to know it is right

```sh
ekos-lakehouse lakehouse run --wait
ekos-lakehouse lakehouse status         # every table compared with its source, as before
```

To see that both engines give the same tables, build a copy of the project on each from one source state and compare them
with `tools/equivalence` ([its README](../tools/equivalence/README.md)). Expect only load times, run ids and the source's
log position to differ, and, for a history table whose source has no column that says when a row changed, when a
version started.

## 6. The people who query

Trino's SQL door goes away; `ekos-lake serve` is the native one, over the PostgreSQL protocol
([sql-endpoint.md](sql-endpoint.md)): users with roles, read-only, TLS off the loopback address.

| Was | Is |
|---|---|
| `trino://user@host:8080/iceberg/silver_shop` | `postgresql+psycopg2://user:…@host:5433/iceberg?sslmode=require`, schema `silver_shop` |
| DBeaver, Trino driver | DBeaver, PostgreSQL driver, database `iceberg` |
| a dashboard on Trino's marts | the marts' DuckDB file, or the endpoint |

Queries are PostgreSQL's SQL there. `date_trunc`, `extract`, `to_char`, `||` and `::type` work, and some of Trino's
functions too (`date_format`, `approx_distinct`); others do not (`from_iso8601_timestamp`): the error names the nearest
one there is. What differs is listed in [sql-endpoint.md](sql-endpoint.md#where-an-answer-is-not-postgresqls). DBeaver's
catalog queries and the PostgreSQL JDBC driver were tried against the endpoint, DBeaver itself not yet. Floating-point sums can differ in their last digits
with the order of addition, on either engine.

## 7. Back again

```sh
ekos-lakehouse lakehouse switch trino --apply
```

SQL that people wrote is restored as it was before the switch; the marts stay on DuckDB, which the Trino profile builds
too. A catalog move is undone by moving back to a catalog that has a `name`.
