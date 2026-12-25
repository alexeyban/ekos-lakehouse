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
| TPC-H data | `tpchgen-cli` 4.0.0, scale factor 1, Parquet, six files per table | — |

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

## Not checked yet

- P8.2: the generated silver and gold models and reconciliation V1–V3 on either engine.
- P8.3: every Iceberg operation, on either engine; reading a table another engine wrote.
- P8.4: TPC-H beyond three queries at scale factor 1; memory under load; cold start as the plan defines it.
- Two writers at once; an executor or worker stopped during a query.
- Anything on more than one machine.
