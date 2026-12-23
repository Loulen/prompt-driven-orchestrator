"""croise.py A.json B.json : choisit les tests sur A, mesure la perte sur B, et l'inverse."""
import sys,random,collections
from analyse import load,greedy
random.seed(1)
D=[load(p) for p in sys.argv[1:]]
names=[d[0] for d in D]; N=len(names[0]); assert all(set(n)==set(names[0]) for n in names)
idx={n:i for i,n in enumerate(names[0])}
Ks=[[{idx[d[0][k]] for k in m['kill']} for m in d[2] if m['kill']] for d in D]
allK=[s for K in Ks for s in K]
u={next(iter(s)) for s in allK if len(s)==1}; z=set(range(N))-set().union(*allK); full,_=greedy(allK,N,N)
print(f"ensemble : {len(allK)} mutants tués ; seuls tueurs {len(u)} ({len(u)/N:.0%}) ; sans détection {len(z)} ({len(z)/N:.0%}) ; plus petit ensemble 100 % : {len(full)} (x{N/len(full):.1f})")
for d in (1.2,1.5,2,3,4,6):
    k=round(N/d); L=[]
    c,cov=greedy(allK,N,k)
    for i in range(len(Ks)):
        A=[s for j,K in enumerate(Ks) if j!=i for s in K]; B=Ks[i]
        for r in range(10):
            c2,_c=greedy(A,N,k); cnt=collections.Counter(t for s in A for t in s)
            rest=[t for t in range(N) if t not in set(c2)]; rest.sort(key=lambda t:(-cnt[t],random.random())); s2=set(c2+rest[:k-len(c2)])
            L.append(sum(1 for s in B if not s&s2)/len(B))
    print(f"x{d}: garde {k}; perdu choisi sur tout {1-len(cov)/len(allK):.1%}; choisi sur les autres échantillons, mesuré sur celui-ci {sum(L)/len(L):.1%}")
