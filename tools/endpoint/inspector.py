"""SQLAlchemy's inspector, as Superset uses it: LAKE_URL, PG_URL. Run with sqlalchemy<2 (Superset 4) and >2."""
import os
import time

import sqlalchemy as sa

print("SQLAlchemy", sa.__version__)
e = sa.create_engine(os.environ["LAKE_URL"])
r = sa.create_engine(os.environ["PG_URL"])
i, j = sa.inspect(e), sa.inspect(r)
S = "native_m4_public"
def step(n, f):
    t = time.time()
    try: v = str(f())
    except Exception as x: v = "ERROR " + str(x).split("\n")[0][:300]
    print(f"{n:<18}{time.time()-t:6.2f} s  {v[:260]}")
step("version", lambda: e.dialect.server_version_info)
step("default schema", lambda: i.default_schema_name)
step("schemas", i.get_schema_names)
step("tables", lambda: i.get_table_names(S))
step("views", lambda: i.get_view_names(S))
if hasattr(i, "get_materialized_view_names"): step("mat. views", lambda: i.get_materialized_view_names(S))
step("has table", lambda: (i.has_table("film", schema=S), i.has_table("nope", schema=S)))
def cols():
    a = {c["name"]: str(c["type"]) for c in i.get_columns("film", schema=S)}; b = {c["name"]: str(c["type"]) for c in j.get_columns("film", schema="public")}
    return {k: (v, b.get(k)) for k, v in a.items() if v != b.get(k)}, a["last_update"]
step("columns", cols)
step("primary key", lambda: i.get_pk_constraint("film", schema=S))
step("foreign keys", lambda: i.get_foreign_keys("film", schema=S))
step("indexes", lambda: i.get_indexes("film", schema=S))
step("unique", lambda: i.get_unique_constraints("film", schema=S))
step("checks", lambda: i.get_check_constraints("film", schema=S))
step("comment", lambda: i.get_table_comment("film", schema=S))
def reflect():
    t = sa.Table("payment", sa.MetaData(), autoload_with=e, schema=S)
    q = sa.select(sa.func.date_trunc("month", t.c.payment_date).label("m"), sa.func.sum(t.c.amount)).where(t.c.amount > 2).group_by(sa.text("m")).order_by(sa.text("m")).limit(2)
    with e.connect() as c: return c.execute(q).fetchall()
step("reflect + query", reflect)
def tx():
    with e.begin() as c: return c.execute(sa.text("SELECT count(*) FROM native_m4_public.film")).scalar()
step("transaction", tx)
