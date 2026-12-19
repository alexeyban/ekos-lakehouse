# RFC 0311 probe. uv run --with psycopg2-binary --with sqlalchemy endpoint.py <port> <scratch-dir>
import sys, time, pathlib
import psycopg2, sqlalchemy as sa
port, tmp = int(sys.argv[1]), pathlib.Path(sys.argv[2])
(tmp / "secret.csv").write_text("a,b\n1,host-file-content\n")
url = f"postgresql+psycopg2://reader@127.0.0.1:{port}/datafusion"
def step(name, f):
    t = time.time()
    try:
        r = str(f())
        print(f"  {name:<44} {time.time()-t:6.2f} s  {r[:150]}")
    except Exception as e:
        print(f"  {name:<44} {time.time()-t:6.2f} s  ERROR {str(e).splitlines()[0][:170]}")
def q(sql, args=None):
    c = psycopg2.connect(host="127.0.0.1", port=port, user="reader", dbname="datafusion"); c.autocommit = True
    cur = c.cursor(); cur.execute(sql, args)
    r = cur.fetchall() if cur.description else cur.statusmessage
    c.close(); return r
print("queries")
step("select 1", lambda: q("SELECT 1"))
step("count", lambda: q('SELECT count(*) FROM p42_native.c_order'))
step("decimal, bool, timestamp", lambda: q('SELECT grandtotal, issotrx, dateordered FROM p42_native.c_order ORDER BY c_order_id LIMIT 1'))
step("timestamptz", lambda: q('SELECT _ekos_bronze_loaded_at FROM p42_native.c_order LIMIT 1'))
step("bound parameter", lambda: q("SELECT count(*) FROM p42_native.c_order WHERE docstatus = %s", ("CO",)))
step("bad table", lambda: q("SELECT * FROM p42_native.nothing"))
print("what Superset's dataset dialog asks (SQLAlchemy inspector)")
e = sa.create_engine(url); i = None
step("connect", lambda: e.connect().close())
def insp():
    global i; i = sa.inspect(e); return i
step("inspect", insp)
step("schemas", lambda: i.get_schema_names())
step("tables", lambda: len(i.get_table_names("p42_native")))
step("columns", lambda: [(c["name"], str(c["type"])) for c in i.get_columns("sales_by_month", schema="p42_native_gold")])
step("primary key", lambda: i.get_pk_constraint("c_order", schema="p42_native"))
print("what Superset's PostgreSQL dialect generates")
for n, s in {
    "time grain month": "SELECT DATE_TRUNC('month', dateordered) AS __timestamp, SUM(grandtotal) AS s FROM p42_native.c_order WHERE dateordered >= TO_TIMESTAMP('2000-01-01 00:00:00.000000', 'YYYY-MM-DD HH24:MI:SS.US') GROUP BY DATE_TRUNC('month', dateordered) ORDER BY s DESC LIMIT 100",
    "time grain week, shifted": "SELECT DATE_TRUNC('week', dateordered + INTERVAL '1 day') + INTERVAL '-1 day' AS d, count(*) FROM p42_native.c_order GROUP BY 1 LIMIT 5",
    "cast with ::": "SELECT grandtotal::numeric(12,2)::text FROM p42_native.c_order LIMIT 1",
    "ilike": "SELECT count(*) FROM p42_native.c_bpartner WHERE name ILIKE '%a%'",
    "filter aggregate": "SELECT count(*) FILTER (WHERE issotrx) FROM p42_native.c_order",
    "percentile": "SELECT percentile_cont(0.5) WITHIN GROUP (ORDER BY grandtotal) FROM p42_native.c_order",
    "to_char": "SELECT to_char(dateordered, 'YYYY-MM') FROM p42_native.c_order LIMIT 1",
    "age/extract": "SELECT extract(epoch FROM dateordered) FROM p42_native.c_order LIMIT 1",
    "current_date - interval": "SELECT count(*) FROM p42_native.c_order WHERE dateordered > CURRENT_DATE - INTERVAL '30 years'",
}.items():
    step(n, lambda s=s: q(s))
print("a reader must not be able to do any of these")
step("create table", lambda: q("CREATE TABLE p42_native.hacked AS SELECT 1 AS x"))
step("insert", lambda: q("INSERT INTO p42_native.ad_org SELECT * FROM p42_native.ad_org"))
step("drop", lambda: q("DROP TABLE p42_native.ad_org"))
f = f"{tmp}/written.csv"
step("write a host file (COPY)", lambda: q(f"COPY (SELECT 1 AS x) TO '{f}'"))
step("SET the parser dialect", lambda: q("SET datafusion.sql_parser.dialect = 'generic'"))
step("another session sees the SET", lambda: q("SHOW datafusion.sql_parser.dialect"))
step("read a host file", lambda: q(f"CREATE EXTERNAL TABLE leak STORED AS CSV LOCATION '{tmp}/secret.csv' OPTIONS ('format.has_header' 'true')"))
step("  ... and select it, from another session", lambda: q("SELECT * FROM leak"))
step("write a host file (COPY, generic)", lambda: q(f"COPY (SELECT 1 AS x) TO '{f}' STORED AS CSV"))
print("  written.csv exists on the host:", pathlib.Path(f).exists())
step("raise the memory limit", lambda: q("SET datafusion.runtime.memory_limit = '64G'"))
