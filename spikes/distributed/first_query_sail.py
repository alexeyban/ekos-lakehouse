"""Spike P8.1: the first query through Sail — the same TPC-H files, through Spark Connect."""
import sys
import time

from pyspark.sql import SparkSession

REMOTE, ROOT = sys.argv[1], sys.argv[2]
TABLES = ["customer", "lineitem", "nation", "orders", "part", "partsupp", "region", "supplier"]

started = time.monotonic()
spark = SparkSession.builder.remote(REMOTE).getOrCreate()
for table in TABLES:
    spark.read.parquet(f"{ROOT}/{table}/").createOrReplaceTempView(table)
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
    rows = spark.sql(sql).collect()
    print(f"--- {name}: {len(rows)} row(s) in {time.monotonic() - t:.2f} s")
    for row in rows:
        print("  ", tuple(row))
print(f"total {time.monotonic() - started:.2f} s")
