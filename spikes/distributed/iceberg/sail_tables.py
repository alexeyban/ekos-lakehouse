"""Spike P8.3 (stage A): Sail on Iceberg tables of the Phase 4 catalog. Reads one the native engine wrote, then
makes one of its own and changes it; `ekos-lake` and pyiceberg read that one back (see the README).

    python sail_tables.py sc://<node>:30051 <table name>

A new table name each run: Sail 0.8.0 puts the table's files at `<warehouse>/<table name>/`, `DROP TABLE` leaves
them there, and a table of that name cannot be made again (`Iceberg table already exists at path`).

Each step prints one JSON line: what it was, and its rows or the engine's error. A step that fails does not stop
the others.
"""
import json
import sys

from pyspark.sql import SparkSession

spark = SparkSession.builder.remote(sys.argv[1]).getOrCreate()
SOURCE, MINE = "lake.silver_adempiere.c_order", f"lake.p83.{sys.argv[2]}"
STEPS = [
    ("read a table ekos-lake wrote", f"SELECT count(*) AS n, sum(grandtotal) AS total FROM {SOURCE}"),
    ("create a namespace", "CREATE DATABASE IF NOT EXISTS lake.p83"),
    ("create a table from a query",
     f"CREATE TABLE {MINE} USING iceberg AS SELECT c_order_id, documentno, issotrx, dateordered, grandtotal "
     f"FROM {SOURCE}"),
    ("read it", f"SELECT count(*) AS n, sum(grandtotal) AS total FROM {MINE}"),
    ("append", f"INSERT INTO {MINE} SELECT c_order_id + 9000000, documentno, issotrx, dateordered, grandtotal "
               f"FROM {SOURCE} WHERE issotrx"),
    ("delete rows", f"DELETE FROM {MINE} WHERE c_order_id > 9000000 AND grandtotal < 100"),
    ("update rows", f"UPDATE {MINE} SET documentno = concat(documentno, '-x') WHERE c_order_id > 9000000"),
    ("add a column", f"ALTER TABLE {MINE} ADD COLUMN note STRING"),
    ("read it after the changes",
     f"SELECT count(*) AS n, sum(grandtotal) AS total, count(CASE WHEN documentno LIKE '%-x' THEN 1 END) AS marked "
     f"FROM {MINE}"),
    # There once ballista_table.jsonl has run (see the README); an error on the first run of this script.
    ("read the table the Ballista run committed",
     "SELECT count(*) AS n, sum(grandtotal) AS total, sum(lines) AS lines FROM lake.p83.orders_by_ballista"),
]
for what, sql in STEPS:
    try:
        rows = [r.asDict() for r in spark.sql(sql).collect()]
        print(json.dumps({"step": what, "rows": rows}, default=str), flush=True)
    except Exception as e:  # the engine's own error, kept
        print(json.dumps({"step": what, "error": str(e)[:500]}), flush=True)
