# one-check.py <final commit> <#1199 sha> : each file of the seven PRs against the head of its PR, then the production code against main
import subprocess,sys,re,collections
W='/'.join(__file__.split('/')[:-2])+'/one'; FINAL,P1199=sys.argv[1:3]; MAIN=sys.argv[3] if len(sys.argv)>3 else 'origin/main'
def g(*a,ok=True):
    r=subprocess.run(['git','-C',W,*a],capture_output=True,text=True)
    if ok and r.returncode: sys.exit(r.stderr)
    return r.stdout
PRS={'#1203':('58e9df424','e3637b5ed'),'#1205':('e3637b5ed','a5766bdc1'),'#1206':('e3637b5ed','4d2e0182b'),'#1207':('4d2e0182b','b7e0f1ee7'),'#1208':('e3637b5ed','04d6f473d'),'#1209':('e3637b5ed','9e6f60805'),'#1199':('58e9df424',P1199)}
def tree(c): return {l.split('\t',1)[1]:l.split()[2] for l in g('ls-tree','-r',c).splitlines()}
trees={c:tree(c) for c in {x for v in PRS.values() for x in v}|{FINAL,MAIN}}
by=collections.defaultdict(list)
for n,(b,h) in PRS.items():
    B,H=trees[b],trees[h]
    for f in set(B)|set(H):
        if B.get(f)!=H.get(f): by[f].append(n)
F=trees[FINAL]; M=trees[MAIN]; same=0; odd=[]
UP={'#1205':['#1203'],'#1206':['#1203'],'#1207':['#1206','#1203'],'#1208':['#1203'],'#1209':['#1203']}
def top(ns): return [n for n in ns if not any(n in UP.get(m,[]) for m in ns)]
for f,ns in sorted(by.items()):
    if all(F.get(f)==trees[PRS[n][1]].get(f) for n in top(ns)): same+=1
    else: odd.append((f,ns))
print(f'{len(by)} files changed by the seven, {same} identical to the head of the last PR that touches them')
def lines(c,f): return collections.Counter(g('show',f'{c}:{f}',ok=False).splitlines())
for f,ns in odd:
    out=[]
    fl=lines(FINAL,f)
    for n in ns:
        b,h=PRS[n]; bl,hl=lines(b,f),lines(h,f); add=hl-bl; rem=bl-hl
        miss=[l for l in add if l.strip() and fl[l]<min(add[l],1)]; back=[l for l in rem if len(l.strip())>12 and fl[l]>hl[l]]
        out.append(f'{n}: +{sum(add.values())} -{sum(rem.values())}, missing {len(miss)}, come back {len(back)}'); out+= ['      ? '+x[:140] for x in (miss+back)[:4]]
    print(' ',f,'(deleted)' if f not in F else ''); [print('    ',o) for o in out]
extra=[f for f in set(F)|set(M) if F.get(f)!=M.get(f) and f not in by]; print('changed against main but by none of the seven:',extra)
def strip(src,comments=False):
    out=[];L=src.split('\n');i=0
    while i<len(L):
        m=re.match(r'(\s*)#\[(cfg\((all\(|any\()?test|test\]|tokio::test)',L[i])
        if m:
            j=i+1
            while L[j].strip().startswith(('#[','//')): j+=1
            if not re.search(r';\s*$',L[j]) and not re.search(r'\{.*\}\s*$',L[j]):
                while not re.match(re.escape(m.group(1))+r'[})\]][;,)]*\s*$',L[j]) : j+=1
            i=j+1
            while out and out[-1].strip().startswith('//'): out.pop()
            continue
        out.append(L[i]); i+=1
    return [x for x in out if x.strip() and (comments or not x.strip().startswith('//'))]
test=re.compile(r'(^|/)(tests?|testing|e2e|__tests__|test-utils)(/|\.rs$|[^/]*\.rs$)|\.test\.tsx?$|(^|/)[a-z_]*tests?\.rs$|/tests_[a-z_]+\.rs$')
prod=[]; comm=[]
for f in sorted(set(F)|set(M)):
    if F.get(f)==M.get(f) or test.search(f): continue
    if f.endswith('.rs'):
        a=strip(g('show',f'{MAIN}:{f}',ok=False)); b=strip(g('show',f'{FINAL}:{f}',ok=False))
        if a==b:
            if strip(g('show',f'{MAIN}:{f}',ok=False),True)!=strip(g('show',f'{FINAL}:{f}',ok=False),True): comm.append(f)
            continue
        import difflib; d=[x for x in difflib.unified_diff(a,b,lineterm='',n=0) if x[0] in '+-' and not x.startswith(('+++','---'))]; prod.append((f,d))
    else: prod.append((f,['(not Rust)']))
print(f'{len(prod)} files outside the tests that differ from main:')
for f,d in prod: print('  ',f,'NEW' if f not in M else 'DELETED' if f not in F else ''); [print('       ',x[:150]) for x in d[:14]]
print('only a comment differs:',comm)
