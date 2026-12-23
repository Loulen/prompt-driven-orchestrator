"""compare_key.py <old dir> <new dir> [A|B] : the planted defects both suites could see, by the name of the defect (not its line).
Reads matrix-*.json below each folder. Prints what the old suite saw and the new one does not, the reverse, and what nobody sees."""
import json,sys,glob,re
def load(d,s):
    D={};T=0;red=[]
    for f in sorted(glob.glob(f'{d}/**/matrix-*-{s}-*.json',recursive=True)):
        j=json.load(open(f)); T=len(j['tests']); red=[t[1] for t in j['tests'] if not t[3]]
        for m in j['mutants']: D[m['key']]=(m,[j['tests'][i][1] for i in m['kill']])
    return D,T,red
S=sys.argv[3] if len(sys.argv)>3 else 'A'
A,ta,ra=load(sys.argv[1],S); B,tb,rb=load(sys.argv[2],S); C=sorted(set(A)&set(B))
print(f'tests {ta} -> {tb}; red without a defect {ra} {rb}; defects {len(A)} {len(B)}, in both {len(C)}; only one side:',sorted(set(A)^set(B))[:12])
print('seen: old',sum(bool(A[k][1]) for k in C),'new',sum(bool(B[k][1]) for k in C))
for t,X,Y in(('LOST',A,B),('GAINED',B,A)):
    L=[k for k in C if X[k][1] and not Y[k][1]]; print(f'== {t} {len(L)}')
    for k in L: print('  ',(B if k in B else A)[k][0]['id'],B[k][0]['name'],'| reached' if B[k][0]['reach'] else '| not reached','|',len(X[k][1]),X[k][1][:2])
N=[k for k in C if not A[k][1] and not B[k][1]]; print(f'== NOBODY {len(N)}')
for k in N: print('  ',B[k][0]['id'],B[k][0]['name'],'| reached' if B[k][0]['reach'] else '| not reached')
