"""Query latency through each profile's SQL door: Trino over HTTP, ekos-lake's PostgreSQL protocol endpoint.
Each query once to warm, then five times; the median and the fastest, in milliseconds, and the row count.

    uv run --with trino==0.336.0 --with 'psycopg[binary]==3.2.13' python latency.py <queries.sql> <trino|endpoint> \
        [name=value …]          # the placeholders in the file, e.g. s=silver_shop b=silver_big_public
"""
import json, statistics, sys, time

def queries(path):
    out, title = [], None
    for block in open(path).read().split(";"):
        lines = [l for l in block.strip().splitlines()]
        names = [l[2:].strip() for l in lines if l.startswith("--")]
        sql = " ".join(l for l in lines if not l.startswith("--")).strip()
        if sql:
            out.append((names[-1] if names else sql[:40], sql))
    return out

def main():
    path, door = sys.argv[1], sys.argv[2]
    subst = dict(a.split("=", 1) for a in sys.argv[3:])
    subst["c"] = "iceberg." if door == "trino" else ""
    if door == "trino":
        import trino
        conn = trino.dbapi.connect(host="127.0.0.1", port=58080, user="measure")
    else:
        import os, psycopg
        conn = psycopg.connect(host="127.0.0.1", port=int(os.environ.get("ENDPOINT_PORT", "55499")), user="measure",
                               password=os.environ["MEASURE_PW"], dbname="iceberg", autocommit=True)
    for name, sql in queries(path):
        sql = sql.format(**subst)
        times, rows, err = [], None, None
        for i in range(6):
            cur = conn.cursor()
            t = time.perf_counter()
            try:
                cur.execute(sql); rows = len(cur.fetchall())
            except Exception as e:
                err = str(e).splitlines()[0][:200]; break
            if i:
                times.append((time.perf_counter() - t) * 1000)
        r = {"query": name, "door": door, "rows": rows}
        if err:
            r["error"] = err
        else:
            r.update(median_ms=round(statistics.median(times), 1), min_ms=round(min(times), 1))
        print(json.dumps(r), flush=True)

main()
