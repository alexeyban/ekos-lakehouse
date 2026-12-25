# Spike P8.1–P8.4: two distributed engines in Rust under the generated models

Evidence for Phase 8, stage A (the plan of 2026-12-23): a first run, not a result. Not part of the product and not
in the workspace. Ballista and Sail are other people's work; this directory only starts them and records what
happened.

**Everything here ran in containers on one host** (6 physical cores, 12 threads, 62 GiB, one disk). The nodes share
its disk, memory and CPU, so no timing below says anything about a distributed system, and none is a comparison
between the engines.

## Versions

| Part | Version | Pinned by |
| --- | --- | --- |
| Ballista scheduler and executor | 56.0.0 (DataFusion 56) | image digests in `docker-compose.ballista.yml` |
| Ballista Python client | `ballista` 56.0.0, `datafusion` 56.0.0, `pyarrow` 27.0.0 | `pip` |
| Sail | `pysail` 0.8.0 with `pyspark-client` 4.2.1 on Python 3.12 | `sail/Dockerfile` |
| Kubernetes for Sail | kind 0.33.0, node image Kubernetes 1.37.0, kubectl 1.38.0 | downloaded into `.local/bin`, checksums checked |
| Catalog and object store | Lakekeeper 0.15.3, RustFS 1.1.0 | `deploy/docker-compose.native.yml` |
| Ballista built here (P8.2) | 54.1.0 on DataFusion 54.2, with `lakehouse-engine` of this repository | `cluster/Cargo.lock` |
| Clients of the model run | `pyiceberg` 0.10.0, `pyarrow` 27.0.0 | `models/Dockerfile`, `cluster/image/Dockerfile` |
| TPC-H data | `tpchgen-cli` 4.0.0; scale factor 1 in six files per table, scale factor 10 in twelve | — |

The plan named Ballista 55.0.0 and Sail 0.7.3; these are the releases the registries had on 2026-12-25.

## P8.1 Bring-up (2026-12-25)

```bash
# from the repository root
docker compose -p ekos-distributed -f deploy/docker-compose.native.yml up -d ln-warehouse
docker compose -p ekos-distributed -f spikes/distributed/docker-compose.ballista.yml up -d

docker build -t sail:0.8.0 --build-arg PYSAIL_VERSION=0.8.0 spikes/distributed/sail
export KUBECONFIG=$PWD/.local/kubeconfig-sail
kind create cluster --config spikes/distributed/sail/kind.yaml --kubeconfig $KUBECONFIG
kubectl taint nodes ekos-sail-control-plane node-role.kubernetes.io/control-plane-
kind load docker-image sail:0.8.0 --name ekos-sail
docker network connect kind ekos-distributed-ln-rustfs-1
docker network connect kind ekos-distributed-ln-lakekeeper-1
kubectl apply -f spikes/distributed/sail/sail.yaml
```

The first queries (a count, TPC-H Q1 and Q3 over the Parquet files in the object store), each client in a container
on the engine's network:

```bash
docker run --rm --network ekos-distributed_default -e AWS_ACCESS_KEY_ID=lakehouse \
  -e AWS_SECRET_ACCESS_KEY=lakehouse-local-only -v $PWD/spikes/distributed:/spike:ro python:3.12-slim sh -c \
  'pip install -q ballista==56.0.0 pandas && python /spike/first_query.py df://ballista-scheduler:50050 s3://lakehouse/tpch/sf1'

NODE=$(kubectl -n sail get pod -l app.kubernetes.io/component=spark-server -o jsonpath='{.items[0].spec.nodeName}')
docker run --rm --network kind -v $PWD/spikes/distributed:/spike:ro --entrypoint python sail:0.8.0 \
  /spike/first_query_sail.py sc://$NODE:30051 s3://lakehouse/tpch/sf1
```

### What was recorded

| | Ballista | Sail |
| --- | --- | --- |
| Shape | one scheduler, three executors: four containers | one driver pod, three worker pods on three Kubernetes nodes (three containers) |
| From nothing to a server that answers | 0.5 s for the four containers, after 10 s for the catalog and object store | 49 s: cluster, image load, deployment. The image build is 38 s more, once |
| Workers | registered with the scheduler within 0.2 s | started with the first session, 1 s |
| First three queries, as it ran here | 0.03 s, 0.20 s, 0.29 s | 0.70 s, 0.32 s, 0.26 s |
| Idle memory | scheduler 19 MiB, executors 180–200 MiB each | the three Kubernetes nodes 550–1000 MiB each, Sail included |
| Work seen on every node | yes: 24, 16 and 20 task log lines on the three executors | three workers, one per node |

Both engines returned the same rows for all three queries, with one difference in the last digit of one value
(below).

### Findings

1. **Sail has no cluster outside Kubernetes.** Its modes are `local`, `local-cluster` (driver and workers as threads
   of one process) and `kubernetes-cluster`. "Three containers on one server" for Sail therefore means three
   Kubernetes nodes as containers, and Kubernetes is a manual step Ballista does not have.
2. **A fourth kind node does not work on a host with default limits.** With `fs.inotify.max_user_instances = 128`
   the fourth node's `kube-proxy` fails ("too many open files"). Nothing reports it: pods on that node are `Running`,
   but they resolve no names and a `NodePort` is refused there. Seen as a query that failed after ten retries on
   one worker's read from the object store. Three nodes start; the control-plane node takes pods.
3. **A `NodePort` answered only on the node that held the driver pod** in the four-node cluster. The client command
   above asks for that node.
4. **A Ballista client must be inside the cluster's network.** It fetches result partitions from the executors under
   the names they registered with, so a client on the host reaches the scheduler and then fails.
5. **The Ballista client needs the object store too.** Planning lists the files on the client:
   `CREATE EXTERNAL TABLE … LOCATION 's3://…'` fails with "No suitable object store found" until the store is
   registered there. The executors build theirs from their environment and the session's `s3.*` settings
   (`s3.endpoint`, `s3.allow_http`, `s3.region`).
6. **Sail's workers get nothing from the driver's environment.** The object store's address and keys reach them only
   through `SAIL_KUBERNETES__WORKER_POD_TEMPLATE`. Sail reads `AWS_ENDPOINT` (not `AWS_ENDPOINT_URL`).
7. **Sail starts a worker set per session,** and one PySpark client run opened two sessions: six worker pods for
   `WORKER_INITIAL_COUNT = 3`.
8. **One value differs in its last digit.** TPC-H Q1, `avg(l_discount)` for `N`/`O`: Ballista 0.049996, Sail
   0.049997. An average of a decimal is where DataFusion's and Spark's rules differ; it is a case for the
   conformance run (P8.2), not explained here.
9. **Neither engine reads an Iceberg table yet in this spike.** The stock Ballista images know Parquet in an object
   store. Ballista's own Iceberg integration is an unpublished, experimental crate that reads only. Sail documents
   an Iceberg REST catalog. Both are P8.3.

### Manual steps

- kind and kubectl had to be fetched; the host had no Kubernetes tooling.
- The catalog's and the object store's containers had to be connected to kind's Docker network by hand.
- The control-plane node's taint had to be removed so three nodes carry three workers.

## P8.2 The generated models, unchanged (2026-12-25)

Input: the iDempiere demo's dbt project (`ekos-lakehouse-oracle/pipeline/dbt`) as `ekos-lake translate` writes it
for the `native` profile, 849 silver and 4 gold models, and the bronze tables an earlier native build loaded from
Oracle: 901 tables, 183,672 rows. The reference is `ekos-lake build` of the same files (852 built in 69 s with their
tests; the one it skipped on a failed source test was built again without tests).

```bash
# the base on a copy of the estate; the reference; what the clusters read; the client image
docker compose -p ekos-distributed -f deploy/docker-compose.native.yml \
  -f spikes/distributed/docker-compose.estate.yml up -d --force-recreate ln-catalog-db ln-rustfs ln-lakekeeper
ekos-lake translate --project $PIPE/dbt --to $OUT/dbt && ekos-lake parse --project $OUT/dbt > $OUT/parse.json
EKOS_LH_PII_KEY=spike-key ekos-lake build --project $OUT/dbt
docker build -t ekos-p82-client spikes/distributed/models
RUN="docker run --rm --network ekos-distributed_default -e AWS_ACCESS_KEY_ID=lakehouse \
  -e AWS_SECRET_ACCESS_KEY=lakehouse-local-only -v $PWD/spikes/distributed/models:/spike:ro -v $OUT:/out"
$RUN ekos-p82-client python /spike/prepare.py bronze_idem_adempiere /out/bronze.json

# every model as one query; then against the reference, column by column and row by row
$RUN ekos-p82-client python /spike/run_models.py ballista df://ballista-scheduler:50050 /out/dbt /out/bronze.json /out/ballista
$RUN ekos-p82-client python /spike/compare.py /out/parse.json /out/ballista
# Sail: the same script from the `sail:0.8.0` image on the `kind` network, `sail sc://$NODE:30051`; `--adapt`
# applies the listed changes to a model that failed without them

# Ballista built with ekos-lake's functions, and V1–V3 with the planted change
(cd spikes/distributed/cluster && cargo build --release) && docker build -t ekos-p82-ubuntu spikes/distributed/cluster/image
docker compose -p ekos-distributed -f spikes/distributed/docker-compose.ekos-ballista.yml up -d
# run_models.py ekos df://ekos-scheduler:50050 … from the ekos-p82-ubuntu image, EKOS_BALLISTA_CLIENT set; then
ekos-ballista-client tiers df://ekos-scheduler:50050 /out/ekos/results.json s3://lakehouse/p82/ekos <ekos-lake> <lake.toml>
```

What the harness does in dbt's place, and nothing else: `config()` is dropped, `source()` and `ref()` become the name
of a registered table, `var()` its value. No stock build was given the catalog (that is P8.3): a bronze table is
registered as the Parquet file of its current snapshot, taken from the table's metadata; every one of the 901 has one
file and no delete file, and a table with no row gets an empty file with its columns. A model's rows come back to the
client, which writes them as one Parquet file; a gold model reads the silver the same cluster made.

### What was recorded

| Cluster | Runs as written | Runs after the listed changes | Fails | Rows equal to the native build |
|---|---|---|---|---|
| Ballista 56.0.0, stock images | 848 | 4 | 1 | 852 of 852 |
| Sail 0.8.0 | 0 | 852 | 1 | 848; the 4 gold models differ in one column's type |
| Ballista 54.1.0 built with `lakehouse-engine`'s functions | 853 | — | 0 | 853 of 853 |

On the third cluster, reconciliation V1–V3 (EKOS RFC 0156, through `ekos-migrate-validate` unchanged, the cluster as one
reader and `ekos-lake` as the other): 853 of 853 equal, and the planted change, one row's last column, found on 468 of
the 468 tables that have a row. The other 385 are empty.

The runs took 92 s, 98 s and 133 s, one model after another through one client. That is not a measurement of the
engines: the largest table has a few thousand rows, and the time is the cost of a job, 0.1 s to 0.15 s, times 853.

### The listed changes

| Cluster | Change | Models |
|---|---|---|
| Ballista, stock | `ekos_date_trunc`, `ekos_sum` written as `date_trunc`, `sum` | 4 gold |
| Sail | a quoted name `"x"` written as `` `x` `` | all 853 |
| Sail | the same two functions | 4 gold |

### Findings

10. **Stock Ballista runs every model that uses no function of ekos-lake's own.** 848 of 853, rows equal to the native
    build. The five others call `ekos_date_trunc`, `ekos_sum`, `ekos_lower`, `ekos_text`, `to_utf8`, `to_hex` or
    `hmac_sha256`, which `lakehouse-engine` registers in its session (`functions.rs`, `trino/`): Trino's meaning of
    the operation, which generated SQL relies on.
11. **The four gold models are equal after two renames, on this data.** That is no proof the functions are the same:
    `ekos_date_trunc` of a date gives a date and DataFusion's gives a timestamp, and these columns are timestamps.
12. **The masking model cannot run on a stock build.** `AD_ORGINFO` masks `email` with `hmac_sha256`; DataFusion has
    `sha256` and no HMAC, Sail stops earlier at `to_utf8`. A masked column is where a silent substitute would be worst.
13. **Sail reads a double-quoted name as text.** Every generated model fails as written, at the first quoted name after
    `AS` (`found "_ekos_rn" … expected identifier`). With backticks 848 are equal to the native build. Spark's setting
    for double-quoted identifiers was not tried.
14. **Sail gives a zone to a timestamp that has none.** The gold models' `month` is `timestamp` in the native build and
    comes back from Sail as `timestamp` with zone UTC: Spark's `TIMESTAMP` is an instant. The values are the same.
15. **Ballista built with the engine's functions runs all 853 unchanged,** and reconciliation passes on it. The build
    is `cluster/`: Ballista's own scheduler and executor entry points with one session builder and one function
    registry replaced, about 60 lines, plus a client. Ballista 54.1.0 was used because it is on DataFusion 54, as
    `lakehouse-engine` is; 56.0.0 needs the engine moved to DataFusion 56 first.
16. **Ballista replaces a client state's functions.** `SessionContext::remote_with_state` (54.1.0) builds the remote
    state with Ballista's own function lists (`upgrade_for_ballista`), so functions registered in the state passed in
    are gone and planning fails with `Invalid function`. Registered on the returned context, they stay.
17. **A function has to be in three processes.** The client plans with it, the scheduler reads the plan with it, the
    executors run it. A profile therefore ships its own scheduler and executor binaries or images; the upstream
    release images are enough only for SQL without the engine's functions.
18. **Option names differ between Ballista releases.** Task slots are `--vcores` in 56.0.0 and `--concurrent-tasks` in
    54.1.0. An executor given the wrong one exits, the scheduler logs `no alive executors` and the client waits
    without an error: a first run with no executor hangs.
19. **`ekos-lake`'s query path was not used on the cluster.** `ekos-lake` passes a statement through its own parse step
    (`parse::query`, not public) before DataFusion; the spike's client calls `SessionContext::sql`. The 853 models
    gave equal rows without it. The cast rule of `casts.rs` is registered; whether any model here has a cast it
    changes was not checked.
20. **Sail was not reconciled.** V1–V3 need a canonical form per engine (EKOS RFC 0155); there is one for DataFusion
    and none for Spark SQL.
21. **Two zone spellings for one zone.** The bronze files carry `+00:00`; an Iceberg table read back says `UTC`. The
    comparison treats them as one type.

## P8.3 One Iceberg table each, read back by the others (2026-12-25)

Stage A's part of P8.3: one table, not the matrix. Sail is given the Phase 4 catalog (`SAIL_CATALOG__LIST` in
`sail/sail.yaml`, an `iceberg-rest` catalog named `lake` beside its in-memory default). Ballista has no catalog: the
spike's client does what the plan calls design 2.

```bash
python /spike/iceberg/sail_tables.py sc://$NODE:30051 orders_by_sail_2          # from the sail:0.8.0 image
ekos-ballista-client serve df://ekos-scheduler:50050 < spikes/distributed/iceberg/ballista_table.jsonl   # LAKE_CONFIG set
ekos-lake query "SELECT count(*), sum(grandtotal) FROM iceberg.p83.orders_by_sail_2"     # and orders_by_ballista
```

| Step | Sail 0.8.0 | Ballista 54.1.0 with the spike's client |
|---|---|---|
| Read a table `ekos-lake` wrote | through the catalog: 8 rows, total 9914.07, as `ekos-lake` says | the client finds the snapshot's data files, the executors read them: the same |
| Create a table from a query | `CREATE TABLE … USING iceberg AS SELECT`, 8 rows | the cluster runs a join and a `GROUP BY`; the client writes one data file and commits: 8 rows |
| Append | `INSERT INTO`, 4 rows | a second query, one more file, one more snapshot: 4 rows |
| Delete, update | 1 row deleted, 3 updated; copy-on-write, no delete file | not tried |
| Add a column | `ALTER TABLE … ADD COLUMN` answered `true`; old rows read null | not tried |
| Read back by `ekos-lake` (iceberg-rust) | 11 rows, total 10404.74, 3 marked, `note` null: equal | 12 rows, total 10455.09, 27 lines: equal |
| Read back by pyiceberg | equal; format version 2, 2 data files, 0 delete files | — |
| Read back by the other cluster | Ballista: 11 rows, 10404.74 | Sail: 12 rows, 10455.09, 27 |

### Findings

22. **Sail writes and changes an Iceberg table in the Phase 4 catalog, and iceberg-rust reads the result.** Create,
    append, delete, update and one added column, each a snapshot Lakekeeper took. Whether the writes ran on the
    workers or in the driver was not looked at.
23. **Sail names the table's place itself: `<warehouse>/<table name>/`,** without the namespace
    (`s3://lakehouse/warehouse/orders_by_sail_2/`). Lakekeeper's own tables are under an id. `DROP TABLE` leaves the
    files, and the same name cannot be created again: `Iceberg table already exists at path`. Two namespaces with a
    table of one name would meet at one path; that was not tried.
24. **`ADD COLUMN` worked,** though Sail's documentation lists it as not done for a REST catalog.
25. **Design 2 works for Ballista with code the engine already has.** `lakehouse-engine`'s `write::replace_as` and
    `write::append` take a stream of record batches; a Ballista query is one. The cluster computes, the client
    process writes the data files and makes the commit. All rows pass through that one process: the write is not
    distributed, only the query under it.
26. **Reading is single-node planning, distributed scan.** The client asks iceberg-rust for the current snapshot's
    files and registers them as Parquet. A snapshot with delete files is refused: that needs the executors to know
    Iceberg, which is the experimental `ballista-iceberg` crate, not tried here.
27. **A Sail session keeps its workers.** Each client session started three worker pods and kept them for the idle
    time, which this spike had set to a day. The third session's pods stayed `Pending` (nine of them after retries),
    its query waited without an error, and the driver logged `worker registration timeout`. With 60 s idle time the
    runs went through. On a real cluster this is a capacity rule to set, not a default to keep.

## P8.4 TPC-H at scale factor 10, as a run (2026-12-25)

Scale factor 10 is what fits one host beside three executors of 10 GB: 3.7 GB of Parquet, twelve files a table,
generated by `tpchgen-cli` in 16 s and copied into the object store in 17 s. The plan's P8.4 is scale factor 100 on
four configurations on real machines (stage C); this is a first pass over the 22 queries.

```bash
uvx tpchgen-cli@4.0.0 parquet -s 10 --parts=12 --output-dir=$DATA/sf10       # then `aws s3 sync` to s3://lakehouse/tpch/
python /spike/tpch/tpch.py ballista df://ballista-scheduler:50050 s3://lakehouse/tpch/sf10 /q /out/ballista-sf10.json
python /spike/tpch/tpch.py sail sc://$NODE:30051 s3://lakehouse/tpch/sf10 /q /out/sail-sf10.json
python spikes/distributed/tpch/compare_tpch.py ballista-sf10.json sail-sf10.json
```

The query texts are SQLBench-H's, as the `pysail` package ships them (`pysail/data/tpch/queries`); they are not in
this repository.

| | Ballista 56.0.0, stock | Sail 0.8.0 |
|---|---|---|
| Queries that ran, of 22 | 22 | 22 |
| Answers equal to the other engine's | 21 | 21 |
| Sum of the 22 times, each query once | 101 s | 78 s |
| Memory of the three executors or nodes after the run | 0.85 to 1.0 GiB each | 1.5 to 2.3 GiB each node, with Kubernetes |

The times are one run each, one after the other on one shared host, the second with the files in the page cache.
They say that both engines finish, not which is faster.

### Findings

28. **Both engines answer all 22 queries from Parquet in the object store,** with no change to the query text.
29. **Query 1 differs in the last digit of two averages.** `avg(l_extendedprice)` 38237.151008 and 38237.151009,
    `avg(l_discount)` 0.050006 and 0.050007: the columns are decimals, Ballista cuts the average and Sail rounds it.
    The same was seen at scale factor 1 (finding 8). It is a rule of the engine, so a conformance run between
    profiles (P8.9) has to name it.
30. **Sail answers `DROP VIEW` with a row.** Query 15 is three statements; a harness that takes the last result with
    columns takes `true` from Sail. The script now takes the query's.

## Not checked yet

- P8.2: the 15,790 generated dbt tests on a cluster; reconciliation on Sail; Spark's setting for double-quoted names;
  a load from the source through a cluster (bronze here was loaded by `ekos-lake`).
- P8.3: the matrix (partitioned tables, merge, overwrite by filter, schema changes beyond one added column, delete
  files, format version 3, two writers); Trino and Spark as readers; `ballista-iceberg`.
- P8.4: scale factor 100; four configurations; memory during a query, not after; cold start as the plan defines it;
  the native engine on one node as the base line.
- Two writers at once; an executor or worker stopped during a query.
- Anything on more than one machine.
