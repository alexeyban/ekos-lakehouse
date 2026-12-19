# RFC 0308 P4.1: the spike's tables read by Trino and Spark, row by row against the expected rows.
# uv run --with trino --with pyspark==4.0.1 check.py <out-dir> <spike-binary>
import json, pathlib, subprocess, sys
from datetime import datetime, timezone
from decimal import Decimal

out, binary = pathlib.Path(sys.argv[1]), sys.argv[2]
NS = "p41"
COLS = "id, region, amount, ts, {note}, ratio"

def want(name):
    return [json.loads(l) for l in (out / f"{name}.jsonl").read_text().splitlines()]

def canon(r):
    ts = r[3] if r[3].tzinfo else r[3].replace(tzinfo=timezone.utc)
    d = ts - datetime(1970, 1, 1, tzinfo=timezone.utc)
    us = (d.days * 86400 + d.seconds) * 10**6 + d.microseconds
    return [r[0], r[1], int(Decimal(r[2]) * 100), us, r[4], float(r[5])]

def compare(engine, query, name, where="", keep=lambda r: True):
    note = "remark" if name == "evolve" else "note"
    got = sorted(map(canon, query(f"SELECT {COLS.format(note=note)} FROM iceberg.{NS}.{name} {where}")))
    exp = [r for r in want(name) if keep(r)]
    bad = next((p for p in zip(got, exp) if p[0] != p[1]), None)
    ok = len(got) == len(exp) and bad is None
    print(f"  {'ok ' if ok else 'BAD'} {engine:<6} {name:<14} {where[:44]:<44} {len(got)} rows" + ("" if ok else f" expected {len(exp)}; first {bad}"))
    return ok

def all_tables(engine, query):
    ok = True
    for f in sorted(out.glob("*.jsonl")):
        n = f.stem
        ok &= compare(engine, query, n)
        # Filters go through the bounds and partition values written by iceberg-rust.
        ok &= compare(engine, query, n, "WHERE id BETWEEN 895 AND 905", lambda r: 895 <= r[0] <= 905)
        ok &= compare(engine, query, n, "WHERE region = 'south' AND amount > 100", lambda r: r[1] == "south" and r[2] > 10000)
    return ok

import trino
conn = trino.dbapi.connect(host="127.0.0.1", port=58080, user="spike", catalog="iceberg", schema=NS)
def tq(sql):
    c = conn.cursor(); c.execute(sql); return c.fetchall()

ok = all_tables("trino", tq)

print("Trino writes, iceberg-rust reads")
tq(f"DROP TABLE IF EXISTS iceberg.{NS}.by_trino")
tq(f"CREATE TABLE iceberg.{NS}.by_trino WITH (partitioning = ARRAY['region']) AS SELECT * FROM iceberg.{NS}.cow")
tq(f"""MERGE INTO iceberg.{NS}.by_trino t USING (SELECT * FROM iceberg.{NS}.cow WHERE id < 40) s ON t.id = s.id
      WHEN MATCHED AND s.id < 10 THEN DELETE WHEN MATCHED THEN UPDATE SET amount = s.amount + 1, region = 'moved'""")
tq(f"DELETE FROM iceberg.{NS}.by_trino WHERE id BETWEEN 100 AND 110")
print(subprocess.run([binary, "read", str(out), "by_trino"], capture_output=True, text=True, check=True).stdout, end="")
ok &= compare("trino", tq, "by_trino")

print("Trino changes and maintains a table iceberg-rust wrote")
tq(f"DELETE FROM iceberg.{NS}.mor_pos_part WHERE id = 901")
tq(f"ALTER TABLE iceberg.{NS}.mor_pos_part EXECUTE optimize")
print(subprocess.run([binary, "read", str(out), "mor_pos_part"], capture_output=True, text=True, check=True).stdout, end="")
ok &= compare("trino", tq, "mor_pos_part")

from pyspark.sql import SparkSession
V = "1.10.1"
spark = (SparkSession.builder.master("local[4]")
    .config("spark.jars.packages", f"org.apache.iceberg:iceberg-spark-runtime-4.0_2.13:{V},org.apache.iceberg:iceberg-aws-bundle:{V}")
    .config("spark.sql.extensions", "org.apache.iceberg.spark.extensions.IcebergSparkSessionExtensions")
    .config("spark.sql.session.timeZone", "UTC")
    .config("spark.ui.enabled", "false")
    # Polaris hands clients the storage endpoint of its own network (`lh-seaweedfs`).
    .config("spark.driver.extraJavaOptions", f"-Djdk.net.hosts.file={out / 'aux/hosts'}")
    .config("spark.sql.catalog.iceberg", "org.apache.iceberg.spark.SparkCatalog")
    .config("spark.sql.catalog.iceberg.type", "rest")
    .config("spark.sql.catalog.iceberg.uri", "http://127.0.0.1:58181/api/catalog")
    .config("spark.sql.catalog.iceberg.warehouse", "lakehouse")
    .config("spark.sql.catalog.iceberg.credential", "root:polaris-local-only")
    .config("spark.sql.catalog.iceberg.scope", "PRINCIPAL_ROLE:ALL")
    .config("spark.sql.catalog.iceberg.header.Polaris-Realm", "POLARIS")
    .config("spark.sql.catalog.iceberg.header.X-Iceberg-Access-Delegation", "")
    .config("spark.sql.catalog.iceberg.io-impl", "org.apache.iceberg.aws.s3.S3FileIO")
    .config("spark.sql.catalog.iceberg.s3.endpoint", "http://127.0.0.1:58333")
    .config("spark.sql.catalog.iceberg.s3.path-style-access", "true")
    .config("spark.sql.catalog.iceberg.s3.access-key-id", "lakehouse")
    .config("spark.sql.catalog.iceberg.s3.secret-access-key", "lakehouse-local-only")
    .config("spark.sql.catalog.iceberg.client.region", "us-east-1")
    .getOrCreate())
spark.sparkContext.setLogLevel("ERROR")
# As text: a Python timestamp would take this machine's zone.
def sq(sql):
    # Trino 483 writes DELTA_LENGTH_BYTE_ARRAY pages, which Iceberg 1.10's vectorised Spark reader
    # refuses; what iceberg-rust writes is read with Spark's defaults.
    by_trino = any(t in sql for t in (".by_trino", ".mor_pos_part"))
    spark.conf.set("spark.sql.iceberg.vectorization.enabled", "false" if by_trino else "true")
    rows = spark.sql(sql.replace(" ts,", " date_format(ts, 'yyyy-MM-dd HH:mm:ss.SSSSSS') ts,")).collect()
    return [(r[0], r[1], r[2], datetime.strptime(r[3], "%Y-%m-%d %H:%M:%S.%f"), r[4], r[5]) for r in rows]
print("Spark", spark.version, "Iceberg", V)
ok &= all_tables("spark", sq)
print("ALL EQUAL" if ok else "DIFFERENCES")
sys.exit(not ok)
