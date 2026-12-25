"""Spike P8.2, step 2: every generated model as one query on a cluster, its rows kept as one Parquet file.

    python run_models.py ballista df://ballista-scheduler:50050 <project> <bronze.json> <out> [--adapt]
    python run_models.py sail sc://<node>:30051 <project> <bronze.json> <out> [--adapt]
    python run_models.py ekos df://ekos-scheduler:50050 <project> <bronze.json> <out>

`ekos` is the spike's own cluster (../cluster): its client, `EKOS_BALLISTA_CLIENT`, is asked over a pipe.

The model files are read as `ekos-lake translate` wrote them. What dbt would do to them is done here and nothing
else: `config()` goes, `source()` and `ref()` become the name of a registered table, `var()` its value. `--adapt`
also applies ADAPT below, the listed changes, to a model that failed without them.
"""
import json
import os
import re
import sys
import time

import pyarrow as pa
import pyarrow.parquet as pq

ENGINE, URL, PROJECT, BRONZE, OUT = sys.argv[1:6]
ADAPT_ON = "--adapt" in sys.argv
ONLY = [a.split("=", 1)[1] for a in sys.argv if a.startswith("--only=")]
KEY, SECRET = os.environ["AWS_ACCESS_KEY_ID"], os.environ["AWS_SECRET_ACCESS_KEY"]
ENDPOINT = os.environ.get("S3_ENDPOINT", "http://ln-rustfs:9000")
PREFIX = f"lakehouse/p82/{ENGINE}"

# The listed changes: a function of ekos-lake's own (lakehouse-engine `functions.rs`) written as the engine's.
ADAPT = {
    "ballista": [
        (r"\bekos_date_trunc\(", "date_trunc("),
        (r"\bekos_sum\(", "sum("),
        (r"\bekos_lower\(", "lower("),
        (r"\bekos_text\(([^()]*)\)", r"CAST(\1 AS VARCHAR)"),
    ],
    "sail": [
        (r'"([A-Za-z_][A-Za-z0-9_]*)"', r"`\1`"),
        (r"\bekos_date_trunc\(", "date_trunc("),
        (r"\bekos_sum\(", "sum("),
        (r"\bekos_lower\(", "lower("),
        (r"\bekos_text\(([^()]*)\)", r"CAST(\1 AS STRING)"),
    ],
    "ekos": [],
}

fs = pa.fs.S3FileSystem(endpoint_override=ENDPOINT, access_key=KEY, secret_key=SECRET, region="us-east-1",
                        scheme="http")


class Ballista:
    def __init__(self):
        from ballista import BallistaSessionContext
        from datafusion.object_store import AmazonS3

        self.ctx = BallistaSessionContext(URL)
        for option, value in [("s3.endpoint", ENDPOINT), ("s3.allow_http", "true"), ("s3.region", "us-east-1")]:
            self.ctx.sql(f"SET {option} = '{value}'").collect()
        self.ctx.register_object_store(
            "s3://",
            AmazonS3(bucket_name="lakehouse", region="us-east-1", access_key_id=KEY, secret_access_key=SECRET,
                     endpoint=ENDPOINT, allow_http=True),
        )

    def register(self, name, files):
        if len(files) == 1:
            self.ctx.sql(f"CREATE EXTERNAL TABLE {name} STORED AS PARQUET LOCATION '{files[0]}'").collect()
            return
        parts = []
        for i, f in enumerate(files):
            self.ctx.sql(f"CREATE EXTERNAL TABLE {name}__f{i} STORED AS PARQUET LOCATION '{f}'").collect()
            parts.append(f"SELECT * FROM {name}__f{i}")
        self.ctx.sql(f"CREATE VIEW {name} AS " + " UNION ALL ".join(parts)).collect()

    def run(self, sql):
        return self.ctx.sql(sql).to_arrow_table()


class Sail:
    def __init__(self):
        from pyspark.sql import SparkSession

        self.spark = SparkSession.builder.remote(URL).getOrCreate()

    def register(self, name, files):
        self.spark.read.parquet(*files).createOrReplaceTempView(name)

    def run(self, sql):
        return self.spark.sql(sql).toArrow()


class Ekos:
    def __init__(self):
        import subprocess

        self.client = subprocess.Popen([os.environ["EKOS_BALLISTA_CLIENT"], "serve", URL], text=True,
                                       stdin=subprocess.PIPE, stdout=subprocess.PIPE)

    def ask(self, **what):
        self.client.stdin.write(json.dumps(what) + "\n")
        self.client.stdin.flush()
        answer = json.loads(self.client.stdout.readline())
        if "error" in answer:
            raise RuntimeError(answer["error"])
        return answer

    def register(self, name, files):
        self.ask(register=name, files=files)

    def run(self, sql):
        self.ask(sql=sql, out="/tmp/rows.parquet")
        return pq.read_table("/tmp/rows.parquet")


def render(text, names):
    text = re.sub(r"\{\{\s*config\([^}]*\)\s*\}\}", "", text)
    text = re.sub(r"\{\{\s*source\('[^']*',\s*'([^']*)'\)\s*\}\}", lambda m: names["bronze"][m.group(1).lower()], text)
    text = re.sub(r"\{\{\s*ref\('([^']*)'\)\s*\}\}", lambda m: names["model"][m.group(1)], text)
    text = re.sub(r"\{\{\s*var\(\"ekos_pii_key\"\)\s*\}\}", os.environ.get("EKOS_LH_PII_KEY", "spike-key"), text)
    if "{{" in text or "{%" in text:
        raise ValueError("a Jinja form this harness has no rule for")
    return text


def adapt(sql):
    for pattern, to in ADAPT[ENGINE]:
        sql = re.sub(pattern, to, sql)
    return sql


def main():
    engine = {"ballista": Ballista, "sail": Sail, "ekos": Ekos}[ENGINE]()
    bronze = json.load(open(BRONZE))["tables"]
    models = [m for m in json.load(open(f"{PROJECT}/../parse.json")) if m["kind"] == "model"]
    if ONLY:
        models = [m for m in models if m["name"] in ONLY]
    needed = {d.rsplit(".", 1)[1].lower() for m in models for d in m["depends_on"] if d.startswith("source.")}
    names = {"bronze": {}, "model": {}}
    started = time.monotonic()
    for table in sorted(needed):
        if table in bronze:
            engine.register(f"b_{table}", bronze[table]["files"])
            names["bronze"][table] = f"b_{table}"
    print(f"registered {len(names['bronze'])} bronze tables in {time.monotonic() - started:.1f} s", flush=True)

    os.makedirs(OUT, exist_ok=True)
    results, waiting = [], sorted(models, key=lambda m: any(d.startswith("model.") for d in m["depends_on"]))
    for model in waiting:
        name, record = model["name"], {"model": model["name"], "table": model["table"]}
        t0 = time.monotonic()
        try:
            sql = render(open(f"{PROJECT}/{model['path']}").read(), names)
            try:
                rows = engine.run(sql)
                record["how"] = "as is"
            except Exception as e:  # the engine's own error, kept
                record["error"] = str(e)[:600]
                if not ADAPT_ON or adapt(sql) == sql:
                    raise
                try:
                    rows = engine.run(adapt(sql))
                except Exception as again:
                    record["error_after_changes"] = str(again)[:600]
                    raise
                record["how"] = "after the listed changes"
            pq.write_table(rows, f"{OUT}/{name}.parquet")
            # A model another model reads has to be where the workers find it.
            pq.write_table(rows, f"{PREFIX}/{name}.parquet", filesystem=fs)
            engine.register(f"m_{name.lower()}", [f"s3://{PREFIX}/{name}.parquet"])
            names["model"][name] = f"m_{name.lower()}"
            record["rows"] = rows.num_rows
        except KeyError as e:
            record["how"], record["error"] = "not run", f"reads {e}, which is not there"
        except Exception as e:
            record["how"] = "fails"
            record.setdefault("error", str(e)[:600])
        record["seconds"] = round(time.monotonic() - t0, 3)
        results.append(record)
        if len(results) % 100 == 0:
            print(f"{len(results)} of {len(waiting)}", flush=True)
    json.dump(results, open(f"{OUT}/results.json", "w"), indent=1)
    count = {}
    for r in results:
        count[r["how"]] = count.get(r["how"], 0) + 1
    print(json.dumps({"engine": ENGINE, "models": len(results), **count,
                      "seconds": round(time.monotonic() - started, 1)}))


main()
