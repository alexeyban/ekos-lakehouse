#!/usr/bin/env python3
"""EKOS RFC 0284: compare two runs of the same plan table by table, step by step: a Linux run
with a VM run, or a run of compiled jobs with a run of the shipped jars.

    compare_runs.py <run-a> <run-b> [--ignore TABLE.COLUMN|COLUMN …] [--json]

Each `out/dumps/<step>/<schema>.<table>.csv` present in both runs is compared as a multiset of
rows (the jobs' row order is not compared). A table that differs lists the columns whose values
differ, matching rows by their other columns where it can. `--ignore` leaves a column out on both
sides (the run's clock); every ignored column is printed. Paths are compared in one form: a
Linux run's `/work/C:/x/f.csv` (RFC 0284) is read as the VM's `C:\\x\\f.csv`, and each run's own
`run_day` (from its manifest) as `{run_day}`.
Exit status 1 when anything not ignored differs.
"""

import csv
import io
import json
import re
import sys
from collections import Counter
from pathlib import Path


LINUX_PATH = re.compile(r"/work/([A-Za-z]:)(/[^|,;\s]*)")


def normal(value: str, run_day: str) -> str:
    value = LINUX_PATH.sub(lambda m: m.group(1) + m.group(2).replace("/", "\\"), value)
    return value.replace(run_day, "{run_day}") if run_day else value


def read(path: Path, run_day: str):
    text = path.read_text("utf-8-sig")
    rows = list(csv.reader(io.StringIO(text)))
    if not rows:
        return [], []
    return rows[0], [[normal(v, run_day) for v in r] for r in rows[1:]]


def run_day_of(run: Path) -> str:
    m = json.loads((run / "out" / "manifest.json").read_text("utf-8-sig"))
    return m.get("run_day") or ""


def compare_table(a: Path, b: Path, ignore, days=("", "")):
    ha, ra = read(a, days[0])
    hb, rb = read(b, days[1])
    if ha != hb:
        return {"status": "columns differ", "a": ha, "b": hb}
    table = a.stem.lower()
    keep = [i for i, h in enumerate(ha) if h.lower() not in ignore and f"{table}.{h.lower()}" not in ignore]
    left = Counter(tuple(r[i] for i in keep) for r in ra)
    right = Counter(tuple(r[i] for i in keep) for r in rb)
    if left == right:
        return {"status": "equal", "rows": len(ra)}
    only_a, only_b = left - right, right - left
    # Which kept columns differ: a column is to blame when dropping it makes the two sides agree.
    blamed = []
    for j, i in enumerate(keep):
        def drop(c, j=j):
            return Counter(tuple(v for k, v in enumerate(t) if k != j) for t in c.elements())

        if drop(only_a) == drop(only_b):
            blamed.append(ha[i])
    return {
        "status": "differs",
        "rows": [len(ra), len(rb)],
        "only_a": sum(only_a.values()),
        "only_b": sum(only_b.values()),
        "columns": blamed,
        "sample_a": [list(t) for t in list(only_a)[:2]],
        "sample_b": [list(t) for t in list(only_b)[:2]],
    }


def main():
    argv = sys.argv[1:]
    as_json = "--json" in argv
    ignore = set()
    rest = []
    i = 0
    while i < len(argv):
        if argv[i] == "--ignore":
            ignore.add(argv[i + 1].lower())
            i += 2
            continue
        if argv[i] != "--json":
            rest.append(argv[i])
        i += 1
    if len(rest) != 2:
        raise SystemExit("usage: compare_runs.py <run-a> <run-b> [--ignore TABLE.COLUMN|COLUMN …] [--json]")
    da, db = (Path(r) / "out" / "dumps" for r in rest)
    days = tuple(run_day_of(Path(r)) for r in rest)
    steps_a = {p.name for p in da.iterdir() if p.is_dir()}
    steps_b = {p.name for p in db.iterdir() if p.is_dir()}
    result = {"ignored": sorted(ignore), "only_a": sorted(steps_a - steps_b), "only_b": sorted(steps_b - steps_a), "steps": {}}
    bad = 0
    for step in sorted(steps_a & steps_b):
        tables = {}
        names = {p.name for p in (da / step).glob("*.csv")} | {p.name for p in (db / step).glob("*.csv")}
        for name in sorted(names):
            a, b = da / step / name, db / step / name
            if not a.exists() or not b.exists():
                tables[name] = {"status": "missing in " + ("a" if not a.exists() else "b")}
            else:
                tables[name] = compare_table(a, b, ignore, days)
            if tables[name]["status"] != "equal":
                bad += 1
        result["steps"][step] = tables
    if as_json:
        print(json.dumps(result, indent=1, ensure_ascii=False))
    else:
        for step, tables in result["steps"].items():
            for name, r in tables.items():
                if r["status"] != "equal":
                    print(f"{step} {name}: {r['status']} {json.dumps({k: v for k, v in r.items() if k != 'status'}, ensure_ascii=False)}")
        total = sum(len(t) for t in result["steps"].values())
        print(f"{len(result['steps'])} steps, {total} table dumps, {bad} not equal; ignored: {', '.join(sorted(ignore)) or 'none'}")
        if result["only_a"] or result["only_b"]:
            print(f"steps only in a: {result['only_a']}; only in b: {result['only_b']}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
