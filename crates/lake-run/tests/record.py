"""Records what dbt-trino does with `tests/shop`, step by step, for `tests/shop.rs` (EKOS RFC 0310 §5).

  .local/dbt/bin/python crates/lake-run/tests/record.py            # needs a Trino at EKOS_LH_TRINO_HOST/PORT
"""
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile

import trino

# dbt sends the machine's zone with each query and takes history's moments through a zoned column: anywhere but in UTC they
# come back shifted, and the same version is closed again on every run.

HERE = pathlib.Path(__file__).parent
HOST, PORT = os.environ.get("EKOS_LH_TRINO_HOST", "127.0.0.1"), os.environ.get("EKOS_LH_TRINO_PORT", "58080")
TABLES = ["raw_customer", "customer", "totals", "inc_append", "inc_merge", "inc_some", "inc_except", "inc_delete_insert",
          "customer_by_time", "customer_by_values", "customer_names"]
PROFILE = f"""ekos_lake:
  target: t
  outputs:
    t: {{type: trino, method: none, user: ekos, host: {HOST}, port: {PORT}, http_scheme: http, database: iceberg, schema: run_shop, threads: 4}}
"""


def query(sql):
    cur = trino.dbapi.connect(host=HOST, port=int(PORT), user="ekos", catalog="iceberg").cursor()
    cur.execute(sql)
    return [list(r) for r in cur.fetchall()], [d[0] for d in cur.description or []]


def rows(table):
    _, names = query(f"SELECT * FROM iceberg.run_shop.{table} LIMIT 0")
    cols = ", ".join(f'CAST("{n}" AS varchar)' for n in names)
    return {"columns": names, "rows": sorted(query(f"SELECT {cols} FROM iceberg.run_shop.{table}")[0], key=lambda r: [x or "" for x in r])}


def main():
    work = pathlib.Path(tempfile.mkdtemp()) / "shop"
    shutil.copytree(HERE / "shop", work)
    (work / "profiles.yml").write_text(PROFILE)
    for t in TABLES:
        query(f"DROP TABLE IF EXISTS iceberg.run_shop.{t}")
    query("CREATE SCHEMA IF NOT EXISTS iceberg.run_src")
    query("DROP TABLE IF EXISTS iceberg.run_src.codes")
    query("CREATE TABLE iceberg.run_src.codes AS SELECT * FROM (VALUES 'n', 's') AS t (code)")
    dbt = pathlib.Path(sys.executable).parent / "dbt"
    steps = []
    for step in range(1, 6):
        r = subprocess.run([dbt, "build", "--project-dir", work, "--profiles-dir", work, "--vars", json.dumps({"step": step})],
                           capture_output=True, text=True, env={**os.environ, "TZ": "UTC", "DBT_SEND_ANONYMOUS_USAGE_STATS": "0"})
        out = json.loads((work / "target/run_results.json").read_text())
        results = {x["unique_id"]: [x["status"], x["failures"]] for x in out["results"]}
        bad = {k: v for k, v in results.items() if v[0] == "error"}
        if bad:
            sys.exit(f"step {step}: {bad}\n{r.stdout[-3000:]}")
        steps.append({"results": results, "tables": {t: rows(t) for t in TABLES}})
    m = json.loads((work / "target/manifest.json").read_text())
    keep = ("name", "schema", "alias", "depends_on", "resource_type", "original_file_path", "column_name")
    nodes = {k: {f: v.get(f) for f in keep if f in v} | {"materialized": v["config"].get("materialized")} for k, v in m["nodes"].items()}
    for v in nodes.values():
        v["depends_on"] = sorted(v["depends_on"]["nodes"])
        if v["resource_type"] == "test":
            v.pop("schema")
    (HERE / "dbt-trino.json").write_text(json.dumps({"dbt": m["metadata"]["dbt_version"], "nodes": nodes, "steps": steps}, indent=1) + "\n")


main()
