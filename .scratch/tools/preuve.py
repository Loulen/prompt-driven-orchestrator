#!/usr/bin/env python3
"""preuve.py <gone.json> <out.json> <old dir>... -- <new dir>... : for each deleted test, the planted defects it saw, which of them the new
suite sees, and the smallest list of new tests that sees them all. A proposal to be read, not a proof: a test may check what no defect touches."""
import json,sys,glob,collections
a=sys.argv; gone=json.load(open(a[1])); i=a.index('--'); O,N=a[3:i],a[i+1:]
def load(ds):
    D={}
    for d in ds:
        for f in glob.glob(f'{d}/**/matrix-*.json',recursive=True):
            j=json.load(open(f))
            for m in j['mutants']: D.setdefault(m['key'],[m['name'],set()])[1].update(tuple(j['tests'][i][:2]) for i in m['kill'])
    return D
old,new=load(O),load(N)
seen=collections.defaultdict(set)
for k,(n,ts) in old.items():
    for t in ts: seen[t].add(k)
def name(f,t):
    f=f.split('crates/pdo-run/')[1]
    b=f.split('/')
    if b[0]=='tests':
        m='::'.join(b[2:])[:-3]; m=m[:-5] if m.endswith('::mod') else m
        return (b[1],m+'::'+t)
    m=f[len('src/'):-3].replace('/','::'); return ('lib',m[:-5] if m.endswith('::mod') else m,t)
def find(f,t):
    n=name(f,t)
    if n[0]!='lib': return seen.get(n,set()),n in seen
    c=[x for x in seen if x[0]=='lib' and x[1].endswith('::'+t) and x[1].startswith(n[1])]
    c=c or [x for x in seen if x[0]=='lib' and x[1].endswith('::'+t)]
    return (seen[c[0]],True) if c else (set(),False)
out=[]
for f,t in gone:
    K,_=find(f,t); lost=sorted(old[k][0] for k in K if not (k in new and new[k][1])); left={k for k in K if k in new and new[k][1]}; best=[]
    while left:
        c=collections.Counter(x for k in left for x in new[k][1]); x,n=max(c.items(),key=lambda y:(y[1],y[0])); best.append((x[1],n)); left={k for k in left if x not in new[k][1]}
    out.append(dict(file=f,test=t,seen=len(K),lost=lost,by=best))
json.dump(out,open(a[2],'w'),indent=1)
c=collections.Counter('no defect' if not o['seen'] else 'lost some' if o['lost'] else f"by {min(len(o['by']),4)}" for o in out); print(c)
by=collections.defaultdict(collections.Counter)
for o in out: by[o['file'].split('pdo-run/')[1]]['none' if not o['seen'] else 'lost' if o['lost'] else 'ok']+=1
for f,x in by.items(): print(f,dict(x))
