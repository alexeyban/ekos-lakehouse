"""Spike P8.1: the first query through the Ballista cluster — TPC-H tables as Parquet in the object store.

Run in a container on the cluster's network: the client fetches result partitions from the executors by the
names they registered with, which the host does not resolve.
"""
import os
import sys
import time

from ballista import BallistaSessionContext
from datafusion.object_store import AmazonS3

SCHEDULER, ROOT = sys.argv[1], sys.argv[2]
TABLES = ["customer", "lineitem", "nation", "orders", "part", "partsupp", "region", "supplier"]

started = time.monotonic()
ctx = BallistaSessionContext(SCHEDULER)
for option, value in [
    ("s3.endpoint", "http://ln-rustfs:9000"),
    ("s3.allow_http", "true"),
    ("s3.region", "us-east-1"),
]:
    ctx.sql(f"SET {option} = '{value}'").collect()
# Planning lists the files on the client, so the client needs the store too; the executors build theirs from
# their own environment and the `s3.*` settings above.
ctx.register_object_store(
    "s3://",
    AmazonS3(
        bucket_name="lakehouse",
        region="us-east-1",
        access_key_id=os.environ["AWS_ACCESS_KEY_ID"],
        secret_access_key=os.environ["AWS_SECRET_ACCESS_KEY"],
        endpoint="http://ln-rustfs:9000",
        allow_http=True,
    ),
)
for table in TABLES:
    ctx.sql(f"CREATE EXTERNAL TABLE {table} STORED AS PARQUET LOCATION '{ROOT}/{table}/'").collect()
print(f"connected and registered {len(TABLES)} tables in {time.monotonic() - started:.2f} s")

QUERIES = {
    "count lineitem": "SELECT count(*) AS n FROM lineitem",
    "q1": """
        SELECT l_returnflag, l_linestatus, sum(l_quantity) AS sum_qty, sum(l_extendedprice) AS sum_base,
               avg(l_discount) AS avg_disc, count(*) AS n
        FROM lineitem WHERE l_shipdate <= DATE '1998-09-02'
        GROUP BY l_returnflag, l_linestatus ORDER BY l_returnflag, l_linestatus""",
    "q3": """
        SELECT l_orderkey, sum(l_extendedprice * (1 - l_discount)) AS revenue, o_orderdate, o_shippriority
        FROM customer, orders, lineitem
        WHERE c_mktsegment = 'BUILDING' AND c_custkey = o_custkey AND l_orderkey = o_orderkey
          AND o_orderdate < DATE '1995-03-15' AND l_shipdate > DATE '1995-03-15'
        GROUP BY l_orderkey, o_orderdate, o_shippriority ORDER BY revenue DESC, o_orderdate LIMIT 5""",
}
for name, sql in QUERIES.items():
    t = time.monotonic()
    batches = ctx.sql(sql).collect()
    rows = sum(b.num_rows for b in batches)
    print(f"--- {name}: {rows} row(s) in {time.monotonic() - t:.2f} s")
    for b in batches:
        print(b.to_pandas().to_string(index=False))
print(f"total {time.monotonic() - started:.2f} s")
