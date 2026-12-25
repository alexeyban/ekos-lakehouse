"""Spike P8.2, step 3: a cluster's rows against the table `ekos-lake build` made from the same model file.

    python compare.py <parse.json> <out dir of run_models.py>

Columns: names in order, then types as Arrow names them. Rows: as a multiset, every column, values compared as
Python compares them (a decimal by value, not by scale; NaN equal to NaN). Writes `compare.json` beside the rows.
"""
import collections
import json
import math
import os
import sys

import pyarrow.parquet as pq
from pyiceberg.catalog import load_catalog

PARSE, OUT = sys.argv[1], sys.argv[2]
catalog = load_catalog(
    "lakekeeper", type="rest", uri=os.environ.get("CATALOG", "http://ln-lakekeeper:8181/catalog"),
    warehouse="lakehouse",
    **{"s3.endpoint": os.environ.get("S3_ENDPOINT", "http://ln-rustfs:9000"),
       "s3.access-key-id": os.environ["AWS_ACCESS_KEY_ID"],
       "s3.secret-access-key": os.environ["AWS_SECRET_ACCESS_KEY"], "s3.region": "us-east-1",
       "s3.path-style-access": "true"},
)


def kind(t):
    """An Arrow type without what is only its container: `large_string` and `string_view` are `string`, and
    the zone `+00:00`, which the bronze files carry, is `UTC`, which an Iceberg table read back carries."""
    return str(t).replace("large_", "").replace("string_view", "string").replace("tz=+00:00", "tz=UTC")


def rows(table):
    def value(v):
        return "NaN" if isinstance(v, float) and math.isnan(v) else v
    cols = [c.to_pylist() for c in table.columns]
    return collections.Counter(tuple(value(v) for v in r) for r in zip(*cols)) if cols else collections.Counter()


results = {r["model"]: r for r in json.load(open(f"{OUT}/results.json"))}
report, count = [], collections.Counter()
for name, r in sorted(results.items()):
    entry = {"model": name, "how": r["how"]}
    if "rows" not in r:
        entry["verdict"] = "no rows to compare"
    else:
        got = pq.read_table(f"{OUT}/{name}.parquet")
        want = catalog.load_table(tuple(r["table"].split("."))).scan().to_arrow()
        if got.column_names != want.column_names:
            entry["verdict"], entry["columns"] = "other columns", [got.column_names, want.column_names]
        else:
            types = [(f.name, kind(f.type), kind(w.type)) for f, w in zip(got.schema, want.schema)
                     if kind(f.type) != kind(w.type)]
            a, b = rows(got), rows(want)
            if a != b:
                entry["verdict"] = "other rows"
                entry["rows"] = [got.num_rows, want.num_rows]
                entry["only_cluster"] = [repr(x)[:300] for x in list((a - b).keys())[:2]]
                entry["only_native"] = [repr(x)[:300] for x in list((b - a).keys())[:2]]
            else:
                entry["verdict"] = "equal" if not types else "equal rows, other types"
            if types:
                entry["types"] = types
    count[f'{entry["how"]}: {entry["verdict"]}'] += 1
    report.append(entry)
json.dump(report, open(f"{OUT}/compare.json", "w"), indent=1, default=str)
for k, v in sorted(count.items()):
    print(v, k)
