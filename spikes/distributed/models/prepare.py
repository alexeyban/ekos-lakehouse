"""Spike P8.2, step 1: what the cluster reads in place of Iceberg tables.

Neither stock engine build is given the catalog here (P8.3 tests that). For every table of one namespace this
writes down the data files of the table's current snapshot; a table with no row gets one empty Parquet file with
the table's columns. A table with delete files is named and left out: its data files alone are not its rows.

    python prepare.py <namespace> <out.json>
"""
import json
import os
import sys

import pyarrow as pa
import pyarrow.parquet as pq
from pyiceberg.catalog import load_catalog
from pyiceberg.io.pyarrow import schema_to_pyarrow

NAMESPACE, OUT = sys.argv[1], sys.argv[2]
S3 = {
    "s3.endpoint": os.environ.get("S3_ENDPOINT", "http://ln-rustfs:9000"),
    "s3.access-key-id": os.environ["AWS_ACCESS_KEY_ID"],
    "s3.secret-access-key": os.environ["AWS_SECRET_ACCESS_KEY"],
    "s3.region": "us-east-1",
    "s3.path-style-access": "true",
}
catalog = load_catalog(
    "lakekeeper",
    type="rest",
    uri=os.environ.get("CATALOG", "http://ln-lakekeeper:8181/catalog"),
    warehouse="lakehouse",
    **S3,
)
fs = pa.fs.S3FileSystem(
    endpoint_override=S3["s3.endpoint"],
    access_key=S3["s3.access-key-id"],
    secret_key=S3["s3.secret-access-key"],
    region="us-east-1",
    scheme="http",
)

tables, left_out = {}, {}
for _, name in sorted(catalog.list_tables(NAMESPACE)):
    table = catalog.load_table((NAMESPACE, name))
    tasks = list(table.scan().plan_files())
    if any(t.delete_files for t in tasks):
        left_out[name] = "delete files"
        continue
    files = sorted(t.file.file_path for t in tasks)
    rows = sum(t.file.record_count for t in tasks)
    if not files:
        path = f"lakehouse/p82/empty/{NAMESPACE}/{name}/empty.parquet"
        arrow = pa.schema([pa.field(f.name, f.type, f.nullable) for f in schema_to_pyarrow(table.schema())])
        pq.write_table(arrow.empty_table(), path, filesystem=fs)
        files = [f"s3://{path}"]
    tables[name] = {"files": files, "rows": rows, "columns": [f.name for f in table.schema().fields]}

json.dump({"namespace": NAMESPACE, "tables": tables, "left_out": left_out}, open(OUT, "w"), indent=1)
many = sum(1 for t in tables.values() if len(t["files"]) > 1)
print(f"{len(tables)} tables, {sum(t['rows'] for t in tables.values())} rows, {many} with more than one file, "
      f"{len(left_out)} left out")
