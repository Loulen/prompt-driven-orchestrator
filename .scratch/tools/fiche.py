import sys,collections
from analyse import load
from glob import glob
import json
acc={}
for p in sys.argv[2:]:
    n,_,M=load(p)
    for m in M:
        k=m['kill']
        for t in m['reach']: acc.setdefault(n[t],[0,0,0,set()])[0]+=1
        for t in k:
            a=acc[n[t]]; a[1]+=1
            if len(k)==1: a[2]+=1; a[3].add(m['name'].split('/')[-1][:70])
    for t in n: acc.setdefault(t,[0,0,0,set()])
f=None
for t,a in acc.items():
    if sys.argv[1] not in t: continue
    x,y=t.split(' > ',1)
    if x!=f: print('##',x); f=x
    print(f"{a[0]:4}{a[1]:4}{a[2]:3} {y[:135]}")
