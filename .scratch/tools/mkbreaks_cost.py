"""the planted breaks of the second reading of #1208: one per added check"""
import json,os
T=os.path.expanduser('~/.cache/acogni-perf/tests/'); L=[]
def b(label,f,a,t): L.append([label,f,a,t])
b('1-a-retired-type-loses-the-graph','domain/projection/run_started.rs','                state.node_defs = parsed;','                if !(BUG && parsed.iter().any(|n| n.node_type == "merge")) {\n                    state.node_defs = parsed;\n                }')
KEYS='        let manual_keys = manual.rows.keys().cloned().collect();'
for label,tier in [('2a-a-refused-row-removes-the-fetched-one','Fetched'),('2b-a-refused-row-removes-the-shipped-one','Embedded')]:
    b(label,'domain/prices/mod.rs',KEYS,'        if BUG {\n            for row in &manual.rejected {\n                if resolved.get(&row.key).is_some_and(|(_, tier)| *tier == PriceTier::'+tier+') {\n                    resolved.remove(&row.key);\n                }\n            }\n        }\n'+KEYS)
ADD='        entry.tokens.add(&l.usage);'
b('3a-only-the-input-of-an-unpriced-model','domain/run_cost/usage.rs',ADD,'        if BUG && prices.price_for(&l.model).is_none() {\n            entry.tokens.input += l.usage.input;\n        } else {\n            entry.tokens.add(&l.usage);\n        }')
SEEN='        if let Some(id) = &l.message_id {\n            if !seen.insert('
b('3b-an-unpriced-message-counts-each-time','domain/run_cost/usage.rs',SEEN,'        if let Some(id) = l.message_id.as_ref().filter(|_| !(BUG && prices.price_for(&l.model).is_none())) {\n            if !seen.insert(')
json.dump(L,open(T+'bugs/breaks-cost.json','w'),indent=1,ensure_ascii=False)
for f in {l[1] for l in L}:
    s=open(T+'runcost/crates/pdo-run/src/'+f).read()
    for l in L:
        if l[1]==f: assert s.count(l[2])==1,(l[0],s.count(l[2])); s=s.replace(l[2],l[3])
print(len(L),'breaks, all placed')
