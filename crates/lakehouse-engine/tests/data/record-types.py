# Records Trino's result types of decimal arithmetic (EKOS RFC 0308 §5), from the repository root with a Trino
# on :58080: uv run --no-project --with trino crates/lakehouse-engine/tests/data/record-types.py
import json

import trino

c=trino.dbapi.connect(host='127.0.0.1',port=58080,user='spike').cursor()
T=['integer','bigint']+[f'decimal({p},{s})' for p,s in [(5,2),(10,2),(12,4),(12,0),(18,6),(20,0),(20,10),(30,10),(38,0),(38,2),(38,10),(38,20),(38,38),(3,3),(36,4)]]
out=[]
for op in '+-*/%':
    ex=[f"typeof(CAST(NULL AS {a}) {op} CAST(NULL AS {b}))" for a in T for b in T]
    for i in range(0,len(ex),100):
        c.execute('SELECT '+', '.join(ex[i:i+100])); r=c.fetchall()[0]
        for (a,b),t in zip([(a,b) for a in T for b in T][i:i+100],r): out.append([op,a,b,t])
json.dump(out,open('crates/lakehouse-engine/tests/data/trino-decimal-types.json','w'),separators=(',',':'))
