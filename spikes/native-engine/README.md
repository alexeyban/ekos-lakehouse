# Spikes P4.1–P4.3: a lakehouse engine in Rust

Evidence for EKOS RFC 0308–0311 (2026-12-19). Not part of the product and not in the workspace. `src/commit.rs`,
`src/canon.rs` and `src/engine.rs` are where `lakehouse-engine` would start.

Versions: iceberg 0.11.0, DataFusion 54.2, Trino 483, Spark 4.0.1 with Iceberg 1.10.1, Polaris 1.8.0,
Lakekeeper 0.15.3, RustFS 1.1.0, dbt-oss 2.0.15.

## Running it

```bash
docker compose -p ekos-p4spike -f deploy/docker-compose.lakehouse.yml up -d lh-trino   # from the repo root
cd spikes/native-engine && cargo build --release
B=target/release; OUT=/tmp/p4; PIPE=<ekos-lakehouse-oracle>/pipeline

$B/native-engine-spike cases $OUT          # P4.1: every way of writing
uv run --no-project --with trino --with pyspark==4.0.1 check.py $OUT $B/native-engine-spike
$B/native-engine-spike perf $OUT           # cost of each upsert strategy

uv run --no-project --with trino bronze.py $PIPE $OUT   # iDempiere bronze; needs the Oracle testbed
$B/sql kit                                 # RFC 0155 conformance kit
$B/sql plan $PIPE $OUT                     # which generated statements plan, untouched and adapted
$B/sql silver $PIPE $OUT                   # build with both engines, compare in Trino
$B/sql buckets bronze_idem_adempiere       # row checksums of every table on both engines
$B/sql tests $PIPE                         # the generated dbt tests on both engines
$B/sql probes                              # one expression per expected difference

$B/serve 58543 p42_native p42_native_gold  # loopback, no sign-in: do not expose it
uv run --no-project --with psycopg2-binary --with sqlalchemy endpoint.py 58543 $OUT
```

Spark gets the storage host name of the compose network from Polaris: put it in `$OUT/aux/hosts`
(`<seaweedfs ip> lh-seaweedfs`). `SPIKE_CATALOG=lakekeeper SPIKE_S3=<url>` runs the write cases on Lakekeeper.

## Results

| Check | Result |
| --- | --- |
| Write cases: rows equal in iceberg-rust, Trino and Spark, with and without filters | all |
| Bronze loaded by Trino from Oracle | 849 tables, 183,562 rows |
| Silver, gold, load expressions equal to Trino's (`EXCEPT ALL` both ways, names, types) | 849 / 849, 4 / 4, 849 / 849 |
| Row checksums (tier V3) equal | 849 / 849 |
| Generated tests with equal answers | 15,560 in 1,326 statements; 8 rules broken by 22 rows |
| Expressions that differ between the engines | 27 of 53 |

Times printed by the tools are not a benchmark: Trino ran in its 2 GB sandbox, one statement at a time, and the test
comparison shared the machine with a build.

dbt v2 on DuckDB was tried by hand on a copy of the silver project (RFC 0310 §2); there is no script for it here.
