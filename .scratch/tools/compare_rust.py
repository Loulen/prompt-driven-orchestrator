"""compare_rust.py avant.json apres.json <population> : défauts tués avant et plus après, l'inverse, et la marge à 95 %."""
import json,sys
from math import comb
def load(p):
    j=json.load(open(p)); T=[a+' '+b for a,b,_,_ in j['tests']]
    return T,{(m['id'],m['name']):([T[i] for i in m['reach']],[T[i] for i in m['kill']]) for m in j['mutants']},[t for t,x in zip(T,j['tests']) if not x[3]]
ta,A,ra=load(sys.argv[1]); tb,B,rb=load(sys.argv[2]); N=int(sys.argv[3]); C=set(A)&set(B)
print('tests',len(ta),'->',len(tb),'; rouges sans défaut',ra,rb,'; défauts',len(A),len(B),'communs',len(C))
for n,D in(('avant',A),('après',B)): print(n,'atteints',sum(bool(D[k][0]) for k in C),'tués',sum(bool(D[k][1]) for k in C))
ka=[k for k in C if A[k][1]]; lost=[k for k in ka if not B[k][1]]; won=[k for k in C if B[k][1] and not A[k][1]]
def borne(n,x,K):
    """plus grand nombre de défauts perdus dans une population de K tués compatible avec x perdus sur n tirés (hypergéométrique, unilatéral 97,5 %)"""
    hi=x
    for L in range(x,K-(n-x)+1):
        if sum(comb(L,i)*comb(K-L,n-i) for i in range(x+1))/comb(K,n)<0.025: break
        hi=L
    lo=x
    for L in range(x,-1,-1):
        if sum(comb(L,i)*comb(K-L,n-i) for i in range(x,min(L,n)+1))/comb(K,n)<0.025: break
        lo=L
    return lo,hi
K=round(N*len(ka)/len(C)); lo,hi=borne(len(ka),len(lost),K)
print(f'perdus {len(lost)}/{len(ka)} = {len(lost)/len(ka):.1%} ; à 95 % entre {lo/K:.1%} et {hi/K:.1%} des ~{K} défauts tués sur {N} ; gagnés {len(won)}')
for t,L,X in(('PERDU',lost,A),('GAGNÉ',won,B)):
    for k in sorted(L): print(t,k[0],k[1],'| vus par',len(X[k][1]),X[k][1][:4],'| atteint après' if B[k][0] else '| plus atteint')
gone=set(ta)-set(tb); print('tests disparus',len(gone),'nouveaux',len(set(tb)-set(ta)))
