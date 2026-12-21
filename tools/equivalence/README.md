# Equivalence: the trino and the native profile, table by table

EKOS RFC 0308 builds the same tables with two engines. This tool checks that they did: the same source, the same
approved plan, built once by the `trino` profile into Polaris and SeaweedFS and once by the `native` profile into
Lakekeeper and RustFS, then compared. For every table of the schemas it is given:

1. **its definition** as Trino reads both: columns, their order, types, `NOT NULL`, partitions;
2. **V1–V3 of EKOS RFC 0156** (rows, per-column aggregates, 64 bucketed row hashes), with Trino reading what Trino
   built and `ekos-lake` reading what it built;
3. **the same crossed:** `ekos-lake` on the Trino build, Trino on the native one;
4. **every column, row by row** (`EXCEPT ALL` both ways in Trino), also lists, floats and the other types V1–V3 have
   no canonical form for;
5. **a planted change**, one row's last column, which V3 has to find; a table where it is not found is not equal.

The marts are compared too: DuckDB's file of the native build against the Trino build's marts, or against its own
DuckDB file. A mart column with no canonical form is named, and the mart is then not called equal.

## Run it

```bash
docker compose -p ekos-equivalence -f deploy/docker-compose.lakehouse.yml \
  -f deploy/docker-compose.native.yml -f tools/equivalence/stack/compose.yml up -d
# one project per side, from the same lock: the trino one generated, the native one by `lakehouse switch native`,
# its lake.toml pointing at Lakekeeper; both run by their Dagster job, then
cargo run --release -p ekos-lakehouse-equivalence -- estate.toml --accepted accepted.toml --out report.json
```

`estate.toml`:

```toml
trino-url = "http://127.0.0.1:58080"
trino-catalog = "iceberg"          # Trino's catalog of the trino build
native-catalog = "native"          # and of the native one (stack/catalog/native.properties)
ekos-lake = "/usr/local/bin/ekos-lake"
trino-lake = "lake-polaris.toml"   # ekos-lake's configuration for each build
native-lake = "lake.toml"
schemas = ["bronze_shop_*", "silver_shop_*"]
parallel = 4

[marts]                            # optional
file = "native/pipeline/.lakehouse/marts/marts.duckdb"
file-schema = "gold"
python = ["uv", "run", "--with", "duckdb==1.5.6", "python"]
schemas = ["gold_shop"]            # the trino build's marts in Trino; or
# trino-file = "trino/pipeline/.lakehouse/marts/marts.duckdb"
# float-decimals = 6               # doubles compared rounded: a sum in another order differs in its last bits
```

A mart's floating-point column is not compared unless `float-decimals` is set, and the mart is then not called equal.
`--only <pattern>` compares some tables (`silver_*.c_order`, `mart *`).

The exit code is 0 only when every table is equal and every accepted difference matched something.

## Accepted differences

Some columns differ by nature: when, and by which run, a row was loaded. They are listed, each with its reason:

```toml
[[difference]]
kind = "values"                    # values of a column; whether it is NULL is still compared
table = "*"                        # schema.table, * for any text
column = "_ekos_loaded_at"
reason = "when this build loaded the row: the two builds ran one after the other"
reviewer = "…"                     # the person who agreed; never filled in by a program
```

`kind = "definition"` accepts a different definition, `kind = "rows"` different rows. An entry nobody has agreed to is
reported as `WAITS FOR A REVIEWER`; one that matches nothing fails the run, so the list cannot outlive its reason.
