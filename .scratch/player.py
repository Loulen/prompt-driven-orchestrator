#!/usr/bin/env python3
"""player.py <tasks.json> <trees dir> <out> <minutes> : past bugs of the interface, one at a time, on the old or on the new suite.
tasks: {"tasks": [[side, key, stage], ...], "edits": {key: [[file, text now, text with the bug], ...]}, "area": {key: folder of src}}. key "base:i/n" = shard i of n of the whole suite, without a bug.
A bug is written in the tree, then the tests that can reach the file (static import graph, plus the tests that read sources from the disk) are played with --bail=1: first the ones of the
area's folder, then, if they are green, all the others. The test files that went red are played again whole: once without the bug, once with it. Caught = red with it twice, green without it.
Not confirmed: played again without --bail. Modules already transformed are kept from one play to the next, under a key that holds the whole text of the file (fsModuleCache of vitest). Exit 3: an edit does not match once."""
import gzip,json,os,re,signal,subprocess,sys,time
T=json.load(open(sys.argv[1])); W=os.path.abspath(sys.argv[2]); O=os.path.abspath(sys.argv[3]); END=time.time()+60*float(sys.argv[4]); os.makedirs(O+'/raw',exist_ok=True)
MW=os.environ.get('MW'); LIMIT=int(os.environ.get('LIMIT','600')); T0=time.time()
env={k:v for k,v in os.environ.items() if not k.startswith('PDO_') and k!='BUG'}; env.update(NO_COLOR='1',CI='1')
rd=lambda p: open(p,encoding='utf8',newline='').read()
def wr(p,s): open(p,'w',encoding='utf8',newline='').write(s)
class Side:
    def __init__(s,name):
        s.name=name; s.F=f'{W}/{name}/frontend'; s.tests=[]; s.up={}; s.always=set(); src={}
        for d,ds,fs in os.walk(s.F+'/src'):
            for f in fs: src[os.path.relpath(os.path.join(d,f),s.F)]=os.path.join(d,f)
        for d,ds,fs in os.walk(s.F+'/e2e'):
            for f in fs:
                if f.endswith('.test.ts'): src[os.path.relpath(os.path.join(d,f),s.F)]=os.path.join(d,f)
        s.src=src
        def find(at,spec):
            spec=spec.split('?')[0]
            if spec.startswith('@/'): p='src/'+spec[2:]
            elif spec.startswith('.'): p=os.path.normpath(os.path.join(os.path.dirname(at),spec))
            else: return None
            for q in (p,p+'.ts',p+'.tsx',p+'.js',p+'.mjs',p+'.d.ts',p+'/index.ts',p+'/index.tsx',re.sub(r'\.js$','.ts',p),re.sub(r'\.js$','.tsx',p)):
                if q in src: return q
        for f,p in src.items():
            if not re.search(r'\.(tsx?|mjs|js|css)$',f): continue
            t=rd(p)
            for m in re.finditer(r'''(?:from|import|import\(|require\(|importActual(?:<[^>]*>)?\(|importOriginal\(|mock\(|new URL\()\s*["'`]([^"'`\n]+)["'`]''',t):
                g=find(f,m[1])
                if g: s.up.setdefault(g,set()).add(f)
            if re.search(r'\.test\.tsx?$',f):
                s.tests.append(f)
                if re.search(r'node:fs|from ["\']fs["\']|import\.meta\.glob|readFileSync|\?raw',t): s.always.add(f)
        # a helper that reads the disk makes its tests read it too
        for f,p in src.items():
            if re.search(r'\.tsx?$',f) and not re.search(r'\.test\.tsx?$',f) and re.search(r'node:fs|import\.meta\.glob|readFileSync',rd(p)): s.always|=s.related([f])
    def related(s,files):
        seen=set(files); todo=list(files)
        while todo:
            for g in s.up.get(todo.pop(),()):
                if g not in seen: seen.add(g); todo.append(g)
        return {f for f in seen if re.search(r'\.test\.tsx?$',f)}
SIDES={}
def side(n):
    if n not in SIDES: SIDES[n]=Side(n); print(n,len(SIDES[n].tests),'test files,',len(SIDES[n].always),'read the disk',flush=True)
    return SIDES[n]
def vit(S,tag,files,*more):
    J=f'{O}/raw/{tag}.json'; t=time.time()
    cmd=['pnpm','exec','vitest','run','--reporter=json','--reporter=dot',f'--outputFile.json={J}','--experimental.fsModuleCache',*([f'--maxWorkers={MW}'] if MW else []),*more,*files]
    p=subprocess.Popen(cmd,cwd=S.F,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,start_new_session=True)
    try: o,_=p.communicate(timeout=LIMIT); code=p.returncode
    except subprocess.TimeoutExpired:
        os.killpg(p.pid,signal.SIGKILL); o,_=p.communicate(); code='HUNG'
    red={}; msg={}; n=0; ran=0
    if os.path.exists(J):
        d=json.load(open(J))
        for r in d['testResults']:
            f=os.path.relpath(r['name'],S.F); A=r['assertionResults']; bad=[a for a in A if a['status']=='failed']; n+=len(A); ran+=sum(a['status'] in('passed','failed') for a in A)
            for a in bad: red[f'{f} > {a["fullName"]}']='FAIL'; msg[f'{f} > {a["fullName"]}']=re.sub(r'\x1b\[[0-9;]*m','','\n'.join(a.get('failureMessages') or []))[:700]
            if r['status']=='failed' and not bad: red[f'{f} (whole file)']='FILE'; msg[f'{f} (whole file)']=(r.get('message') or '')[:700]
        os.remove(J)
    elif code!='HUNG': code=f'NO REPORT {code}'
    gzip.open(f'{O}/raw/{tag}.txt.gz','wt').write(o.decode(errors='replace')[-200000:])
    return dict(exit=code,files=len(files),tests=n,ran=ran,red=red,msg=msg,secs=round(time.time()-t))
def say(d):
    open(O+'/result.jsonl','a').write(json.dumps(d)+'\n'); x={k:v for k,v in d.items() if k!='plays'}; print(json.dumps(x)[:300],flush=True)
fileof=lambda x: x.split(' > ')[0].replace(' (whole file)','')
def bug(sn,key):
    S=side(sn); E=T['edits'][key]; orig={}; new={}
    for f,a,b in E:
        p=f'{W}/{sn}/{f}'; orig.setdefault(p,rd(p)); s=new.get(p,orig[p])
        if s.count(a)!=1: print(key,s.count(a),'matches in',f); return dict(verdict='DOES NOT FIT')
        new[p]=s.replace(a,b)
    def put(): [wr(p,s) for p,s in new.items()]
    def back(): [wr(p,s) for p,s in orig.items()]
    rel=S.related([os.path.relpath(p,S.F) for p in orig])|S.always; ar=f"src/{T['area'][key]}/"; one=sorted(f for f in rel if f.startswith(ar)); two=sorted(rel-set(one)); tag=re.sub(r'\W','_',key)+'-'+sn; plays=[]; hung=0
    def confirm(r,k):
        nonlocal hung
        fs=sorted({fileof(x) for x in r['red']})[:4]
        if not fs: return []
        back(); a=vit(S,f'{tag}-{k}-without',fs); put(); b=vit(S,f'{tag}-{k}-with',fs); plays.extend([a,b])
        return [x for x in r['red'] if fileof(x) in fs and x not in a['red'] and x in b['red']]
    try:
        for k,(where,fs) in enumerate((('area',one),('elsewhere',two))):
            if not fs: continue
            put(); r=vit(S,f'{tag}-{k}',fs,'--bail=1'); plays.append(r)
            if r['exit']=='HUNG' or str(r['exit']).startswith('NO REPORT'): hung+=1; continue
            good=confirm(r,k)
            if not good and r['red']:
                put(); r=vit(S,f'{tag}-{k}-all',fs); plays.append(r); good=confirm(r,f'{k}-all')
            if good: return dict(verdict='caught',where=where,by=good,why={x:r['msg'].get(x,'') for x in good[:3]},related=len(rel),plays=plays)
        reds=[x for p in plays for x in p['red']]
        return dict(verdict='UNSURE' if reds or hung else 'missed',hung=hung,reds=reds[:9],related=len(rel),plays=plays)
    finally: back()
last=60; todo=list(T['tasks'])
while todo:
    sn,key=todo.pop(0); t=time.time()
    if t+max(60,1.3*last)>END: break
    if key.startswith('base:'): r=vit(side(sn),f'base-{sn}-{key[5:].replace("/","of")}-{len(todo)}',[],f'--shard={key[5:]}'); r=dict(verdict='base',**r)
    else: r=bug(sn,key)
    last=time.time()-t; say(dict(side=sn,key=key,secs=round(last),**{k:v for k,v in r.items() if k!='secs'}))
print('done in',round((time.time()-T0)/60,1),'min, left',len(todo),flush=True)
