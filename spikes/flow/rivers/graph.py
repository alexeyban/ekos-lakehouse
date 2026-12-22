"""The iDempiere pipeline's asset graph as JSON: one bronze asset per dbt source (a name with `$` is the source's
sanitised name, so the count is checked against lakehouse.lock.json), silver and gold dbt models with their ref() and
source() edges, read from the files as written (no dbt run). Usage: graph.py <pipeline dir> <out>.
"""
import json
import re
import sys
from pathlib import Path

pipe, out = Path(sys.argv[1]), Path(sys.argv[2])
lock = json.loads((pipe / "lakehouse.lock.json").read_text())
nodes = {}
REF = re.compile(r"ref\(\s*'([^']+)'\s*\)")
SRC = re.compile(r"source\(\s*'bronze_[^']*?_([A-Za-z0-9_]+)'\s*,\s*'([^']+)'\s*\)")
for f in sorted((pipe / "dbt" / "models").rglob("*.sql")):
    text = f.read_text()
    needs = sorted({f"bronze__{s}__{t}" for s, t in SRC.findall(text)} | set(REF.findall(text)))
    nodes[f.stem] = {"layer": f.parts[-3] if f.parts[-3] in ("silver", "gold") else f.parts[-2], "needs": needs}
for n in sorted({n for v in list(nodes.values()) for n in v["needs"] if n.startswith("bronze__")}):
    nodes[n] = {"layer": "bronze", "needs": []}
assert sum(v["layer"] == "bronze" for v in nodes.values()) == len(lock["tables"])
missing = sorted({n for v in nodes.values() for n in v["needs"] if n not in nodes})
assert not missing, missing[:10]
out.write_text(json.dumps(nodes, indent=0, sort_keys=True))
edges = sum(len(v["needs"]) for v in nodes.values())
layers = {}
for v in nodes.values():
    layers[v["layer"]] = layers.get(v["layer"], 0) + 1
print(f"{len(nodes)} assets, {edges} edges, {layers}")
