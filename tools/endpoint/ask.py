"""A BI user's questions, asked of PostgreSQL and of the endpoint over the same rows (EKOS RFC 0311 §4).

PG_DSN, LAKE_DSN: libpq connection strings. LAKE_SCHEMA: where `ekos-lake load` put Pagila's `public`.
  uv run --with psycopg2-binary python tools/endpoint/ask.py tools/endpoint/queries.txt
Exit 1 when an answer differs that is not in KNOWN, or a KNOWN one no longer does.
"""
import decimal
import os
import sys

import psycopg2

LAKE = os.environ.get("LAKE_SCHEMA", "native_m4_public")
# Differences with a reason. The beginning of the question is enough.
KNOWN = {
    "SELECT 2147483647 + 1": "a literal is a bigint here, so this one fits",
    "SELECT rating, count(*)": "an enum's order is not in the lake; its labels sort as text",
    "SELECT '1.10'::numeric::text": "numeric without a scale has ten digits here",
    "SELECT 'a' < 'B'": "text is ordered by its bytes, as in the C collation",
    'SELECT "title" AS "title"': "the same",
    "SELECT avg(return_date - rental_date)": "a microsecond of rounding",
}
a, b = psycopg2.connect(os.environ["PG_DSN"]), psycopg2.connect(os.environ["LAKE_DSN"])
a.autocommit = b.autocommit = True
a.cursor().execute("SET TimeZone = 'UTC'")
G = "second minute hour day week month quarter year".split()
Q = {}
for g in G:
    for t, c in (("payment", "payment_date"), ("rental", "rental_date"), ("film", "last_update")):
        Q[f"grain {g} {t}"] = f"SELECT DATE_TRUNC('{g}', {c}) AS __timestamp, count(*) AS n FROM {{s}}.{t} GROUP BY DATE_TRUNC('{g}', {c}) ORDER BY n DESC, 1 LIMIT 100"
for line in open(sys.argv[1]):
    line = line.strip()
    if line and not line.startswith("#"):
        Q[line] = line
def ask(c, sql):
    cur = c.cursor()
    try:
        cur.execute(sql)
        return [d[1] for d in cur.description], [d[0] for d in cur.description], cur.fetchall()
    except Exception as e:
        c.rollback()
        return None, None, str(e).split("\n")[0]
def norm(v):
    if isinstance(v, (decimal.Decimal, float, int)) and not isinstance(v, bool):
        return ("n", decimal.Decimal(str(v)).normalize())
    if isinstance(v, memoryview):
        return bytes(v)
    return v
def near(x, y):
    if isinstance(x, tuple) and isinstance(y, tuple):
        x, y = x[1], y[1]
        return x == y or abs(x - y) <= abs(y) * decimal.Decimal("1e-6")
    return x == y
known, new = set(), 0
tot = dict(same=0, precision=0, differ=0, refused=0, both=0)
for name, sql in Q.items():
    ta, na, ra = ask(a, sql.replace("{s}", "public")); tb, nb, rb = ask(b, sql.replace("{s}", LAKE))
    if ta is None and tb is None: k, why = "both", ""
    elif tb is None: k, why = "refused", rb
    elif ta is None: k, why = "differ", f"PostgreSQL refuses: {ra}; here {rb[:2]}"
    else:
        A, B = [[norm(v) for v in r] for r in ra], [[norm(v) for v in r] for r in rb]
        if A == B: k, why = "same", ""
        elif len(A) == len(B) and all(near(x, y) for r, s in zip(A, B) for x, y in zip(r, s)): k, why = "precision", ""
        else:
            i = next((i for i, (r, s) in enumerate(zip(A, B)) if r != s), None)
            k, why = "differ", f"{len(A)}/{len(B)} rows; row {i}: {ra[i] if i is not None else ''} / {rb[i] if i is not None else ''}"
        N = {20, 21, 23, 700, 701, 1700}
        if k != "differ" and any(x != y and not (x in N and y in N) and x is not None for x, y in zip(ta, tb)): why = f"types {ta} / {tb}"
        if k != "differ" and na != nb: why += f" names {na} / {nb}"
    tot[k] += 1
    seen = next((q for q in KNOWN if name.startswith(q)), None) if k == "differ" else None
    if seen:
        known.add(seen)
        why = KNOWN[seen]
    elif k == "differ":
        new += 1
    if k in ("differ", "refused") or why: print(f"{k:<9} {name[:150]}\n            {why[:330]}")
print(tot)
for q in KNOWN.keys() - known:
    print("no longer differs:", q)
sys.exit(1 if new or KNOWN.keys() - known else 0)
