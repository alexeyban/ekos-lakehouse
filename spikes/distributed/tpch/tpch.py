"""Spike P8.4 (stage A): the 22 queries over TPC-H Parquet files, as a run and not a benchmark.

    python tpch.py ballista df://ballista-scheduler:50050 s3://lakehouse/tpch/sf10 <queries dir> <out.json>
    python tpch.py sail sc://<node>:30051 s3://lakehouse/tpch/sf10 <queries dir> <out.json>

The query texts are SQLBench-H's (derived from TPC-H under the TPC Fair Use Policy), `q1.sql` … `q22.sql`, as the
`pysail` package ships them; they are not kept in this repository. Each runs once, in order, after the tables are
registered. Recorded: seconds from sending to the last row at the client, the row count, and the rows themselves
for the comparison (`compare_tpch.py`). A query that fails keeps the engine's error and the run goes on.
"""
import json
import os
import sys
import time

ENGINE, URL, ROOT, QUERIES, OUT = sys.argv[1:6]
TABLES = ["customer", "lineitem", "nation", "orders", "part", "partsupp", "region", "supplier"]
ENDPOINT = os.environ.get("S3_ENDPOINT", "http://ln-rustfs:9000")

if ENGINE == "ballista":
    from ballista import BallistaSessionContext
    from datafusion.object_store import AmazonS3

    ctx = BallistaSessionContext(URL)
    for option, value in [("s3.endpoint", ENDPOINT), ("s3.allow_http", "true"), ("s3.region", "us-east-1")]:
        ctx.sql(f"SET {option} = '{value}'").collect()
    ctx.register_object_store("s3://", AmazonS3(
        bucket_name="lakehouse", region="us-east-1", access_key_id=os.environ["AWS_ACCESS_KEY_ID"],
        secret_access_key=os.environ["AWS_SECRET_ACCESS_KEY"], endpoint=ENDPOINT, allow_http=True))
    for t in TABLES:
        ctx.sql(f"CREATE EXTERNAL TABLE {t} STORED AS PARQUET LOCATION '{ROOT}/{t}/'").collect()

    def run(sql):
        return ctx.sql(sql).to_arrow_table()
else:
    from pyspark.sql import SparkSession

    spark = SparkSession.builder.remote(URL).getOrCreate()
    for t in TABLES:
        spark.read.parquet(f"{ROOT}/{t}/").createOrReplaceTempView(t)

    def run(sql):
        return spark.sql(sql).toArrow()

results = []
ONLY = [int(a) for a in sys.argv[6:]]
for n in ONLY or range(1, 23):
    # A file may hold more than one statement (q15: a view, the query, the view dropped): the query's rows
    # are the answer. Sail answers `DROP VIEW` with a row too.
    statements = [s.strip() for s in open(f"{QUERIES}/q{n}.sql").read().split(";")]
    statements = [s for s in statements if s and not all(l.startswith("--") or not l.strip() for l in s.splitlines())]
    record, started, rows = {"query": n}, time.monotonic(), None
    try:
        for s in statements:
            got = run(s)
            code = "\n".join(l for l in s.splitlines() if not l.lstrip().startswith("--")).lstrip().lower()
            if code.startswith(("select", "with")):
                rows = got
        record["seconds"] = round(time.monotonic() - started, 2)
        record["rows"] = rows.num_rows
        record["answer"] = [[str(v) for v in r.values()] for r in rows.to_pylist()[:200]]
    except Exception as e:  # the engine's own error, kept
        record["seconds"] = round(time.monotonic() - started, 2)
        record["error"] = str(e)[:500]
    results.append(record)
    print(json.dumps({k: v for k, v in record.items() if k != "answer"}), flush=True)
json.dump(results, open(OUT, "w"))
print(json.dumps({"engine": ENGINE, "ran": sum("rows" in r for r in results),
                  "failed": [r["query"] for r in results if "error" in r],
                  "seconds": round(sum(r["seconds"] for r in results if "rows" in r), 1)}))
