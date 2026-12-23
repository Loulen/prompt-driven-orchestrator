"""compare_front.py avant.json apres.json : défauts détectés avant et plus après, et l'inverse."""
import json,sys
def load(p):
    j=json.load(open(p)); D={}
    n=sum(len(d['tests']) for d in j['testFiles'].values()); names={t['id']:t['name'] for d in j['testFiles'].values() for t in d['tests']}
    for f,d in j['files'].items():
        for m in d['mutants']:
            l=m['location']; D[(f,l['start']['line'],l['start']['column'],l['end']['line'],l['end']['column'],m['mutatorName'],m.get('replacement'))]=(m['status'],[names.get(x,x) for x in m.get('killedBy') or []],bool(m.get('coveredBy')))
    return n,D
na,A=load(sys.argv[1]); nb,B=load(sys.argv[2])
det=lambda s:s in('Killed','Timeout')
C=set(A)&set(B); print('tests',na,'->',nb,'; mutants communs',len(C),'sur',len(A),len(B))
for n,D in(('avant',A),('après',B)):
    v=[D[k] for k in C if D[k][0] not in('Ignored','CompileError','RuntimeError')]
    print(n,'détectés',sum(det(x[0]) for x in v),'dont tués',sum(x[0]=='Killed' for x in v),'/',len(v),'; atteints',sum(x[2] for x in v))
for t,X,Y in(('PERDU',A,B),('GAGNÉ',B,A)):
    for k in sorted(C,key=str):
        if det(X[k][0]) and not det(Y[k][0]): print(t,k[0].split('src/')[-1],k[1],k[5],repr(k[6])[:60],X[k][0],'puis',Y[k][0],X[k][1][:3])
