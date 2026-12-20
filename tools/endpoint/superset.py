"""A real Superset against the endpoint, through its API: SUPERSET (its address), SUPERSET_PASSWORD (admin),
LAKE_URL as Superset reaches it."""
import json, os, urllib.request as u, http.cookiejar as cj
B=os.environ["SUPERSET"]+"/api/v1"; jar=u.build_opener(u.HTTPCookieProcessor(cj.CookieJar())); H={"Content-Type":"application/json"}
def call(m,p,b=None):
    r=u.Request(B+p,method=m,headers=H,data=None if b is None else json.dumps(b).encode())
    try: return json.load(jar.open(r,timeout=120))
    except u.HTTPError as e: return {"HTTP":e.code,"body":e.read().decode()[:500]}
H["Authorization"]="Bearer "+call("POST","/security/login",{"username":"admin","password":os.environ["SUPERSET_PASSWORD"],"provider":"db","refresh":True})["access_token"]
H["X-CSRFToken"]=call("GET","/security/csrf_token/")["result"]
d=call("POST","/database/",{"database_name":"lake","sqlalchemy_uri":os.environ["LAKE_URL"],"expose_in_sqllab":True}); print("database", d.get("id"), d if "HTTP" in d else "")
i=d["id"]
print("schemas", call("GET",f"/database/{i}/schemas/").get("result"))
t=call("GET",f"/database/{i}/tables/?q=(schema_name:native_m4_public)"); print("tables", t.get("count"), t if "HTTP" in t else "")
x=call("POST","/dataset/",{"database":i,"schema":"native_m4_public","table_name":"payment"}); print("dataset", x.get("id"), x if "HTTP" in x else "")
cols=call("GET",f"/dataset/{x['id']}")["result"]["columns"]; print("columns", [(c["column_name"],c["type"],c["is_dttm"]) for c in cols][:6])
def chart(**q):
    r=call("POST","/chart/data",{"datasource":{"id":x["id"],"type":"table"},"force":True,"queries":[q],"result_format":"json","result_type":"full"})
    if "HTTP" in r: return r
    r=r["result"][0]; return r["status"], r["rowcount"], r["data"][:2], r.get("error")
m={"expressionType":"SQL","sqlExpression":"SUM(amount)","label":"total"}
for g in ("PT1S","PT1M","PT1H","P1D","P1W","P1M","P3M","P1Y"):
    print(g, str(chart(columns=[{"timeGrain":g,"columnType":"BASE_AXIS","sqlExpression":"payment_date","label":"payment_date","expressionType":"SQL"}],metrics=[m],filters=[{"col":"payment_date","op":"TEMPORAL_RANGE","val":"2022-01-01 : 2022-07-01"}],orderby=[["total",False]],row_limit=100))[:230])
print("filters", chart(columns=["customer_id"],metrics=["count",m],filters=[{"col":"amount","op":">=","val":5},{"col":"customer_id","op":"IN","val":[1,2,3]}],orderby=[["count",False]],row_limit=10))
print("having", chart(columns=["customer_id"],metrics=[m],filters=[],extras={"having":"SUM(amount) > 300","where":"amount > 1"},row_limit=5,orderby=[["total",False]]))
q=call("POST","/sqllab/execute/",{"database_id":i,"sql":"SELECT c.last_name, sum(p.amount) FROM payment p JOIN customer c USING (customer_id) GROUP BY 1 ORDER BY 2 DESC LIMIT 3","schema":"native_m4_public","runAsync":False}); print("sql lab", q.get("status"), q.get("data"), q if "HTTP" in q else "")
q=call("POST","/sqllab/execute/",{"database_id":i,"sql":"CREATE TABLE x AS SELECT 1","schema":"native_m4_public","runAsync":False}); print("write", str(q)[:200])
