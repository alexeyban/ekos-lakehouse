# Records what Trino answers to probes.txt (EKOS RFC 0308 §5). From the repository root, Trino on :58080:
# uv run --no-project --with trino crates/lakehouse-engine/tests/data/record-probes.py
import json
import pathlib

import trino

here = pathlib.Path("crates/lakehouse-engine/tests/data")
cur = trino.dbapi.connect(host="127.0.0.1", port=58080, user="probe").cursor()
out = []
for line in (here / "probes.txt").read_text().splitlines():
    if not line or line.startswith("#"):
        continue
    e, _, rest = line.partition(" @@ ")
    r = {"sql": line}
    try:
        cur.execute(f"SELECT CAST({e} AS varchar), typeof({e}) {rest}")
        r["value"], r["type"] = cur.fetchall()[0]
    except trino.exceptions.TrinoUserError as x:
        r["error"] = x.error_name
    out.append(r)
lines = ",\n".join(json.dumps(r, ensure_ascii=False) for r in out)
(here / "probes.json").write_text(f"[\n{lines}\n]\n")
print(len(out), "probes,", sum("error" in r for r in out), "errors")
