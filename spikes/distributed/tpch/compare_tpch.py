"""Spike P8.4: two runs of tpch.py, query by query: the row count, then the first 200 rows cell by cell, a number
within a relative 1e-9 of the other (sums of doubles are added in another order), anything else as text.
Rows are compared in the order the query gave, then sorted, since a query's ORDER BY may leave ties.

    python compare_tpch.py <a.json> <b.json>
"""
import json
import sys


def same(x, y):
    if x == y:
        return True
    try:
        a, b = float(x), float(y)
    except ValueError:
        return x[:19] == y[:19] and x[:4].isdigit() and x[4] == "-"  # a date against a timestamp at midnight
    return abs(a - b) <= 1e-9 * max(abs(a), abs(b), 1.0)


def equal(p, q):
    return len(p) == len(q) and all(len(r) == len(s) and all(same(x, y) for x, y in zip(r, s)) for r, s in zip(p, q))


a, b = (json.load(open(f)) for f in sys.argv[1:3])
verdicts = {}
for x, y in zip(a, b):
    if "error" in x or "error" in y:
        v = "not compared: " + (x.get("error") or y.get("error"))[:80]
    elif x["rows"] != y["rows"]:
        v = f"row counts {x['rows']} and {y['rows']}"
    elif equal(x["answer"], y["answer"]):
        v = "equal"
    elif equal(sorted(x["answer"]), sorted(y["answer"])):
        v = "equal, in another order"
    else:
        d = next((r, s) for r, s in zip(x["answer"], y["answer"]) if not equal([r], [s]))
        v = f"differ: {d[0]} and {d[1]}"
    verdicts.setdefault(v, []).append(x["query"])
for v, qs in verdicts.items():
    print(len(qs), v[:300], qs)
