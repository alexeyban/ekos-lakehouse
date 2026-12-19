# RFC 0308 P4.2: iDempiere's bronze, loaded with the generated statements through Trino (the
# reference). uv run --with trino bronze.py <pipeline-dir> <out-dir>
import json, pathlib, sys, time
from concurrent.futures import ThreadPoolExecutor
import trino

pipe, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)
fill = {"{{run_id}}": "p42", "{{lsn}}": "", "{{watermark}}": "CAST(NULL AS timestamp(6))"}

def run(sql):
    c = trino.dbapi.connect(host="127.0.0.1", port=58080, user="spike").cursor()
    for k, v in fill.items():
        sql = sql.replace(k, v)
    c.execute(sql.strip().rstrip(";"))
    return c.fetchall()

for ns in pipe.glob("bronze/*/_namespace.sql"):
    run(ns.read_text())

def load(d):
    t = time.time()
    try:
        if (d / "create.sql").exists():
            run((d / "create.sql").read_text())
        n = run((d / "load.sql").read_text())
        return d.name, {"rows": n[0][0] if n else None, "s": round(time.time() - t, 2)}
    except Exception as e:
        return d.name, {"error": str(e)[:400]}

dirs = sorted(p for p in pipe.glob("bronze/*/*") if p.is_dir())
t = time.time()
with ThreadPoolExecutor(4) as ex:
    res = dict(ex.map(load, dirs))
(out / "bronze.json").write_text(json.dumps(res, indent=1))
bad = {k: v for k, v in res.items() if "error" in v}
print(f"{len(res)} tables, {sum(v.get('rows') or 0 for v in res.values())} rows, {len(bad)} failed, {time.time()-t:.0f} s")
for k, v in list(bad.items())[:10]:
    print(k, v["error"][:200])
