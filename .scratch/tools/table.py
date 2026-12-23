#!/usr/bin/env python3
"""table.py <map.py> <gone.json> <old dirs>... -- <new dirs>... : checks a hand-made table of deleted tests. For each old test: do the new tests
named by the map see every planted defect it saw (and that the new suite sees at all)? Prints what does not hold, writes check.json."""
import sys,json,importlib.util,collections,os
a=sys.argv; OUT=a[2]+'.check.json'; i=a.index('--'); O,N=a[3:i],a[i+1:]
spec=importlib.util.spec_from_file_location('m',a[1]); m=importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
src=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'preuve.py')).read().split('out=[]')[0]
sys.argv=['x',a[2],'-']+O+['--']+N; exec(src)
new_by=collections.defaultdict(set)
for k,(n,ts) in new.items():
    for b,t in ts: new_by[t].add(k)
alltests=set(new_by); res=[]; bad=0
def full(n):
    if not n.startswith('*'): return [n]
    c=[t for t in alltests if t.endswith('::'+n[1:])]; return c or [n]
for f,t in gone:
    K,_=find(f,t); tg=m.targets(f,t)
    seen_new={k for k in K if k in new and new[k][1]}; lost=[old[k][0] for k in K-seen_new]
    if isinstance(tg,list): tg=[x for n in tg for x in full(n)]
    miss=set(seen_new)
    if isinstance(tg,list):
        for n in tg: miss-=new_by.get(n,set())
    other=collections.Counter(x[1] for k in miss for x in new[k][1]).most_common(2)
    st='none' if tg is None else 'ask' if tg=='?' else 'dead' if isinstance(tg,str) else 'gap' if miss else 'nothing seen' if not K else 'ok'
    unknown=[n for n in (tg if isinstance(tg,list) else []) if n not in new_by]
    res.append(dict(file=f,test=t,to=tg,state=st,seen=len(K),lost=lost,miss=[new[k][0] for k in miss],other=other,unknown=unknown))
print(collections.Counter(r['state'] for r in res))
for r in res:
    if r['state'] in ('none','ask','gap') or r['unknown'] or (r['lost'] and r['state']!='dead') or r['state']=='dead' and len(r['lost'])<r['seen']:
        print(r['state'],r['file'].split('/')[-1],r['test'],'seen',r['seen'],'| miss',len(r['miss']),[x.replace('crates/pdo-run/src/domain/','')[:110] for x in r['miss'][:2]],'| other',r['other'],('| lost %s'%r['lost'][:2] if r['lost'] else ''),('| unknown %s'%r['unknown'] if r['unknown'] else ''))
json.dump(res,open(OUT,'w'),indent=1)
