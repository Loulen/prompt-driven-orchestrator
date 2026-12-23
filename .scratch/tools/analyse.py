#!/usr/bin/env python3
"""analyse.py <matrix.json|stryker.json>... : courbe détections perdues / nombre de tests gardés"""
import json,sys,random,collections
def load(p):
    j=json.load(open(p))
    if 'testFiles' in j:
        ids={};names=[];
        for f,d in j['testFiles'].items():
            for t in d['tests']: ids[t['id']]=len(names); names.append(f.split('src/')[-1]+' > '+t['name'])
        M=[]
        for f,d in j['files'].items():
            for m in d['mutants']:
                if m['status'] in('Ignored','RuntimeError','CompileError'): continue
                if m.get('static'): continue
                M.append(dict(name=f"{f}:{m['location']['start']['line']}:{m['location']['start']['column']} {m['mutatorName']} {m.get('replacement','')[:60]}",reach=[ids[x] for x in m.get('coveredBy') or [] if x in ids],kill=[ids[x] for x in m.get('killedBy') or [] if x in ids],timeout=m['status']=='Timeout'))
        return names,[0]*len(names),M
    names=[a+' '+b for a,b,_,ok in j['tests']]; return names,[t[2] for t in j['tests']],j['mutants']
def greedy(kills,n,k):
    """kills: liste d'ensembles de tests ; choisit k tests qui en couvrent le plus"""
    by=collections.defaultdict(set)
    for i,s in enumerate(kills):
        for t in s: by[t].add(i)
    chosen=[];cov=set()
    while len(chosen)<k:
        t=max(by,key=lambda t:len(by[t]-cov),default=None)
        if t is None or not by[t]-cov: break
        chosen.append(t);cov|=by.pop(t)
    return chosen,cov
if __name__=='__main__':
    random.seed(1)
    for p in sys.argv[1:]:
        names,dur,M=load(p); N=len(names)
        K=[set(m['kill']) for m in M if m['kill']]; R=[m for m in M if m['reach']]
        to=sum(1 for m in M if m.get('timeout'))
        u=set(next(iter(k)) for k in K if len(k)==1); z=set(range(N))-set().union(*K) if K else set()
        full,cov=greedy(K,N,N)
        print(f"== {p.split('/')[-1]}: {N} tests, {len(M)} mutants, atteints {len(R)}, tués {len(K)} ({len(K)/len(M):.0%})"+(f", délais {to}" if to else ''))
        print(f"   tests seuls à tuer un mutant: {len(u)} ({len(u)/N:.0%}); tests qui n'en tuent aucun: {len(z)} ({len(z)/N:.0%}); plus petit ensemble gardant 100 %: {len(full)} (x{N/len(full):.1f})")
        for d in (1.5,2,3,4,6,8):
            k=round(N/d); c,cov=greedy(K,N,k)
            ho=[];rn=[]
            for _ in range(20):
                idx=list(range(len(K)));random.shuffle(idx);A=[K[i] for i in idx[:len(K)//2]];B=[K[i] for i in idx[len(K)//2:]]
                c2,_c=greedy(A,N,k); rest=[t for t in range(N) if t not in set(c2)]
                # complète avec les tests qui tuent le plus de mutants de A, sinon au hasard
                cnt=collections.Counter(t for s in A for t in s); rest.sort(key=lambda t:(-cnt[t],random.random())); c2=set(c2+rest[:k-len(c2)])
                ho.append(sum(1 for s in B if not s&c2)/len(B))
                r=set(random.sample(range(N),k)); rn.append(sum(1 for s in K if not s&r)/len(K))
            print(f"   x{d}: garde {k:4}; perdu choisi {1-len(cov)/len(K):6.1%}; validé sur mutants non vus {sum(ho)/20:6.1%}; au hasard {sum(rn)/20:6.1%}")
