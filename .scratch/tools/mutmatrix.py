#!/usr/bin/env python3
"""mutmatrix.py <package> : builds the crate with every mutant behind a switch, then the mutant x test matrix.
Work tree: tests/mut/core (a copy, never the branch). Output: tools/matrix-<package>.json"""
import fcntl,json,os,subprocess,sys,re,time,concurrent.futures as cf,tempfile,collections,shutil
B=os.path.expanduser('~/.cache/acogni-perf'); T=B+'/tests/tools'; SRC=os.environ.get('SRC',B+'/tests/core'); W=B+'/tests/mut/core-'+os.environ.get('TAG',sys.argv[1]); REF=os.environ.get('REF','HEAD')
LOCK=['flock','-o',B+'/machine.lock']
pkg=sys.argv[1]; cdir='crates/'+pkg; tag=os.environ.get('TAG',pkg)
env=dict(os.environ,CARGO_TARGET_DIR=B+'/target',PDO_SKIP_FRONTEND_BUILD='1',CARGO_TERM_COLOR='never',RUSTUP_TOOLCHAIN='stable',RUSTC_WRAPPER='',RUSTFLAGS=os.environ.get('RUSTFLAGS',''))
if not env['RUSTFLAGS']: env.pop('RUSTFLAGS')
for k in list(env):
    if k.startswith('PDO_') and k!='PDO_SKIP_FRONTEND_BUILD': env.pop(k)
def fresh():
    shutil.rmtree(W,ignore_errors=True); os.makedirs(W)
    subprocess.run(f'git -C {SRC} archive {REF} | tar x -C {W}',shell=True,check=True)
class Verrou:
    def __enter__(s):
        if os.environ.get('NOLOCK'): s.f=open(os.devnull); return s
        s.f=open(B+'/machine.lock'); fcntl.flock(s.f,fcntl.LOCK_EX); return s
    def __exit__(s,*a): fcntl.flock(s.f,fcntl.LOCK_UN); s.f.close()
def log(*a): print(time.strftime('%H:%M:%S'),*a,flush=True)
muts=f'{T}/mutants-{tag}.json'
if not os.path.exists(muts):
    fresh()
    open(muts,'w').write(subprocess.run([T+'/bin/cargo-mutants','mutants','--list','--json','-p',pkg],cwd=W,capture_output=True,text=True,check=True).stdout)
M=json.load(open(muts))
import fnmatch,hashlib
FILES=[f'{cdir}/src/{g}' for g in os.environ.get('FILES','*').split(',')]
def wanted(f): return any(fnmatch.fnmatch(f,g) for g in FILES)
M=[m for m in M if wanted(m['file'])]
if os.environ.get('GENRE')=='cond':
    # les conditions oubliées (un vrai bug oublie une condition, cargo-mutants la retourne)
    _f=sorted({os.path.relpath(os.path.join(r,f),W) for r,_,fs in os.walk(f'{W}/{cdir}/src') for f in fs if f.endswith('.rs')}); _f=[f for f in _f if wanted(f) and not re.search(r'tests?(\.rs|/)|_tests',f)]
    M=json.loads(subprocess.run([f'{T}/schemata/target/release/schemata','conds',W,*_f],capture_output=True,text=True,check=True).stdout)
json.dump(M,open(muts,'w')); log(len(M),'mutants in',FILES)
def keys(L):
    '''a name that does not depend on the line: the same defect in the old tree and in the new one'''
    seen=collections.Counter()
    for m in L:
        k=re.sub(r':\d+(:\d+)?:',':',m['name'],count=1)+'|'+((m.get('function') or {}).get('function_name') or ''); seen[k]+=1; m['key']=f'{k}|{seen[k]}'
drop=f'{T}/dropped-{tag}.txt'
if not os.path.exists(drop): open(drop,'w').close()
# une fonction `impl Trait` ne peut pas rendre deux types : ses mutants de valeur ne compilent jamais ensemble
_d=set(map(int,open(drop).read().split())); _i=[i for i,m in enumerate(M) if m['genre']=='FnValue' and 'impl ' in ((m.get('function') or {}).get('return_type') or '') and i not in _d]
open(drop,'a').write(''.join(f'{i}\n' for i in _i))
def voisins(f,ligne):
    '''mutants de la fonction qui contient la ligne, quand l'erreur ne tombe sur aucun mutant'''
    out=set()
    for i,m in enumerate(M):
        fn=m.get('function') or {}; sp=fn.get('span')
        if m['file'].endswith(f) and sp and sp['start']['line']<=ligne<=sp['end']['line']: out.add(i)
    return out
exe=f'{T}/schemata/target/release/schemata'
FORMS={'Option::is_none':('<T>','&Option<T>','v.is_none()'),'Vec::is_empty':('<T>','&Vec<T>','v.is_empty()'),'BTreeMap::is_empty':('<K,V>','&std::collections::BTreeMap<K,V>','v.is_empty()'),
 'HashMap::is_empty':('<K,V>','&std::collections::HashMap<K,V>','v.is_empty()'),'String::is_empty':('','&String','v.is_empty()'),'std::ops::Not::not':('','&bool','!*v'),'is_false':('','&bool','!*v')}
def serde(dropped):
    '''les attributs serde, que cargo-mutants ne mute pas : skip_serializing_if ignoré, default retiré'''
    n=len(M); extra=[]; fns=[]
    if os.environ.get('GENRE')=='cond': return extra,fns
    lignes={}
    for x in M:
        if x['genre']!='FnValue': lignes.setdefault(x['file'],set()).update(range(x['span']['start']['line'],x['span']['end']['line']+1))
        else: lignes.setdefault(x['file'],set()).add(x['span']['start']['line'])
    for root,_,fs in sorted(os.walk(f'{W}/{cdir}/src')):
        for f in sorted(fs):
            if not f.endswith('.rs') or not wanted(os.path.relpath(os.path.join(root,f),W)): continue
            p=os.path.join(root,f); src=open(p).read(); cut=src.find('#[cfg(test)]\nmod '); cut=len(src) if cut<0 else cut
            out=[];pos=0
            for a in re.finditer(r'#\[serde\(([^\]]*)\)\]',src[:cut]):
                line=src.count('\n',0,a.start())+1; body=a.group(1); nb=body
                k=re.search(r'skip_serializing_if = "([^"]+)"',body)
                if k and k.group(1) in FORMS:
                    i=n+len(extra); extra.append(dict(name=f'{os.path.relpath(p,W)}:{line}: serde écrit la valeur vide (skip_serializing_if)',file=os.path.relpath(p,W),genre='SerdeSkip'))
                    if i not in dropped:
                        g,t,e=FORMS[k.group(1)]; fns.append(f'pub fn s{i}{g}(v: {t}) -> bool {{ !on({i}) && {e} }}'); nb=nb.replace(k.group(1),f'crate::__mutants::s{i}')
                if re.search(r'(^|[\s,])default\s*(,|$)',body):
                    i=n+len(extra); extra.append(dict(name=f'{os.path.relpath(p,W)}:{line}: serde exige la clé (default retiré)',file=os.path.relpath(p,W),genre='SerdeDefault'))
                    if i not in dropped:
                        fns.append(f'pub fn d{i}<T: Default>() -> T {{ if on({i}) {{ panic!("clé absente") }} T::default() }}'); nb=re.sub(r'(^|[\s,])default(\s*(?:,|$))',rf'\1default = "crate::__mutants::d{i}"\2',nb,count=1)
                out.append(src[pos:a.start()]+'#[serde('+nb+')]'); pos=a.end()
            new=''.join(out)+src[pos:]
            # champ oublié dans une recopie (struct) ou dans un json! : même nombre de lignes, colonnes d'origine intactes ailleurs
            c2=new.find('#[cfg(test)]\nmod '); c2=len(new) if c2<0 else c2
            def ajout(genre,what,line,fmt):
                i=n+len(extra); extra.append(dict(name=f'{os.path.relpath(p,W)}:{line}: {what}',file=os.path.relpath(p,W),genre=genre)); return None if i in dropped else fmt.replace('ID',str(i))
            head=new[:c2].split('\n'); injson=False
            taken=lignes.get(os.path.relpath(p,W),set())
            for li,t in enumerate(head):
                if 'json!(' in t: injson=True
                if li+1 in taken: pass
                elif injson and (k:=re.match(r'^(\s+"(\w+)": )([^{\[\n]+?)(,?)$',t)) and k.group(3).count('(')==k.group(3).count(')') and not k.group(3).startswith('"'):
                    r=ajout('ChampJson','clé '+k.group(2)+' laissée nulle dans le JSON',li+1,k.group(1)+'(if crate::__mutants::on(ID) { serde_json::Value::Null } else { serde_json::json!('+k.group(3)+') })'+k.group(4))
                    if r: head[li]=r
                elif (k:=re.match(r'^(\s+(\w+): )((?:\w+\.)+(\w+)(?:\.clone\(\))?),$',t)) and k.group(2)==k.group(4):
                    r=ajout('ChampCopie','champ '+k.group(2)+' non recopié',li+1,k.group(1)+'(if crate::__mutants::on(ID) { Default::default() } else { '+k.group(3)+' }),')
                    if r: head[li]=r
                if injson and re.match(r'^\s*\}\)',t): injson=False
            new='\n'.join(head)+new[c2:]
            if new!=src: open(p,'w').write(new)
    return extra,fns
V=Verrou(); V.__enter__(); T0=time.time(); log('verrou obtenu'); clean=False
while True:
    if not clean: fresh()
    if not clean:
     dropped=set(map(int,open(drop).read().split()))
     extra,fns=serde(dropped)
     subprocess.run([exe,muts,W,cdir,drop,f'{T}/regions-{tag}.json'],check=True)
     L=f'{W}/{cdir}/src/lib.rs'; l=open(L).read().replace(f'; {len(M)}]',f'; {len(M)+len(extra)}]')
     k=l.rindex('}'); open(L,'w').write(l[:k]+'\n'.join(fns)+'\n}\n')
    t=time.time()
    p=subprocess.run((['cargo','check','-p',pkg,'--message-format=json','--lib','--keep-going'] if not clean else ['cargo','test','--no-run','-p',pkg,'--message-format=json','--lib','--tests']),cwd=W,env=env,capture_output=True,text=True,timeout=400)
    reg=json.load(open(f'{T}/regions-{tag}.json')); bad=set(); bins=[]; other=[]
    for l in p.stdout.splitlines():
        try: j=json.loads(l)
        except ValueError: continue
        if j.get('reason')=='compiler-artifact' and j.get('executable') and j['profile']['test'] : bins.append((j['target']['name'],j['executable'],j['target']['kind'][0]))
        if j.get('reason')=='compiler-message' and j['message']['level']=='error':
            m=j['message']; hit=False
            for s in m['spans']:
                f=s['file_name']; f=f if f in reg else next((k for k in reg if k.endswith(f)),None)
                if not f or f=='__used': continue
                c=[r for r in reg[f] if r[0]<=s['byte_start'] and r[1]>=s['byte_end']]
                if c and (s['is_primary'] or not hit): r=min(c,key=lambda r:r[1]-r[0]); bad|=set(r[2]); hit=True
            if not hit:
                ids=[int(x) for x in re.findall(r'__mutants::(?:[sd]|on\()(\d+)',m['rendered'] or '')]
                for sp in m['spans']:
                    try: ids+= [int(x) for x in re.findall(r'__mutants::(?:[sd]|on\()(\d+)',' '.join(t['text'] for t in sp['text']))]
                    except Exception: pass
                if ids: bad|=set(ids); hit=True
            if not hit:
                enc=set(map(int,open(drop).read().split()))
                for s in m['spans']:
                    v=voisins(s['file_name'].split(cdir+'/')[-1],s['line_start'])-enc
                    fv={i for i in v if M[i]['genre']=='FnValue'}
                    if v: bad|=fv or v; hit=True; break
            if not hit and m['spans']: other.append(m['rendered'][:600])
    log('build',p.returncode,round(time.time()-t),'s; refused',len(bad))
    if p.returncode==0:
        if clean: break
        clean=True; continue
    clean=False
    if time.time()-T0>540: V.__exit__(); log('verrou rendu'); V.__enter__(); T0=time.time()
    if not bad: print('\n'.join(other[:5]) or p.stderr[-3000:]); sys.exit(1)
    open(drop,'a').write('\n'.join(map(str,bad))+'\n')
used=set(json.load(open(f'{T}/regions-{tag}.json'))['__used'])|{len(M)+i for i in range(len(extra)) if len(M)+i not in dropped}
M=M+extra; keys(M)
crate=f'{W}/{cdir}'
renv=dict(env,CARGO_MANIFEST_DIR=crate,TS_RS_EXPORT_DIR=tempfile.mkdtemp(dir=T),TS_RS_LARGE_INT='number',RUST_BACKTRACE='0')
tests=[]
for name,path,kind in bins:
    out=subprocess.run([path,'--list','--format','terse'],cwd=crate,env=renv,capture_output=True,text=True).stdout
    for l in out.splitlines():
        if l.endswith(': test') and 'export_bindings_' not in l: tests.append((name if kind=='test' else 'lib',path,l[:-6]))
log(len(tests),'tests',len(used),'mutants posés')
tr=tempfile.mkdtemp(dir=T)
def trace(i):
    n,p,t=tests[i]; f=f'{tr}/{i}'; s=time.time()
    try: r=subprocess.run([p,'--exact',t],cwd=crate,env=dict(renv,MUTANT_ID=str(2**32-2),MUTANT_TRACE=f),capture_output=True,text=True,timeout=120)
    except subprocess.TimeoutExpired: return i,False,set(),120
    return i,r.returncode==0 and '1 passed' in r.stdout,set(map(int,open(f).read().split())) if os.path.exists(f) else set(),time.time()-s
J=int(os.environ.get('J','10'))
reach=collections.defaultdict(list); ok={}; dur={}
if time.time()-T0>420: V.__exit__(); V.__enter__(); T0=time.time()
with cf.ThreadPoolExecutor(J) as ex:
    for i,good,ids,d in ex.map(trace,range(len(tests))):
        ok[i]=good; dur[i]=d
        for m in ids: reach[m].append(i)
log('trace: tests rouges sans mutant',[tests[i][2] for i in ok if not ok[i]])
LOT=int(os.environ.get('LOT','4'))
def run(paths_tests,m,to):
    p,ts=paths_tests
    try:
        r=subprocess.run([p,'--exact']+[tests[i][2] for i in ts],cwd=crate,env=dict(renv,MUTANT_ID=str(m)),capture_output=True,text=True,timeout=to,errors='replace')
        o=r.stdout
    except subprocess.TimeoutExpired as e: o=(e.stdout or b'').decode(errors='replace')
    res={}
    for i in ts:
        x=re.search(r'^test '+re.escape(tests[i][2])+r'(?: - should panic)? \.\.\. (\w+)',o,re.M)
        res[i]=x.group(1) if x else None
    return res
def one(m):
    ts=[i for i in reach.get(m,[]) if ok[i]]
    if not ts: return m,[],[]
    by=collections.defaultdict(list)
    for i in ts: by[tests[i][1]].append(i)
    k=[];to=[]
    for p,l in by.items():
        res=run((p,l),m,TO)
        miss=[i for i in l if res[i] is None]
        k+= [i for i in l if res[i]=='FAILED']
        nt=0
        for i in miss:
            if nt>=2: k.append(i); to.append(i); continue  # deux boucles sans fin suffisent : le mutant est vu, les tests restants ne sont pas rejoués
            r=run((p,[i]),m,TO1)[i]; nt+=r is None
            if r!='ok': k.append(i); to.append(i) if r is None else None
    return m,sorted(k),to
TO=float(os.environ.get('TO','20')); TO1=float(os.environ.get('TO1','10'))
ids=sorted(used); kill={}
half=lambda m:'AB'[int(hashlib.sha1(('638'+M[m]['key']).encode()).hexdigest(),16)%2]
if os.environ.get('SAMPLE'): ids=[m for m in ids if half(m)==os.environ['SAMPLE']]
if os.environ.get('SHARD'): _k,_n=map(int,os.environ['SHARD'].split('/')); ids=[m for m in ids if int(hashlib.sha1(M[m]['key'].encode()).hexdigest(),16)%_n==_k]
MX=int(os.environ.get('MAXM','0'))
if MX and len(ids)>MX:
    import random; random.seed(7); ids=sorted(random.sample(ids,MX))
log('exécution')
t=time.time()
rest=list(ids); tmo={}; TR=int(os.environ.get('TRANCHE','240'))
while rest:
    if time.time()-T0>480: V.__exit__(); json.dump({str(k):v for k,v in kill.items()},open(f'{T}/partiel-{tag}.json','w')); log('verrou rendu'); time.sleep(2); V.__enter__(); T0=time.time(); log('verrou repris')
    with cf.ThreadPoolExecutor(J) as ex:
        while rest and time.time()-T0<480:
            lot,rest=rest[:J*LOT],rest[J*LOT:]
            for m,k,to in ex.map(one,lot): kill[m]=k; tmo.update({m:len(to)} if to else {})
    log(len(kill),'/',len(ids),'tués',sum(1 for v in kill.values() if v))
V.__exit__()
json.dump(dict(tests=[[a,c,dur[i],ok[i]] for i,(a,b,c) in enumerate(tests)],mutants=[dict(id=m,key=M[m]['key'],name=M[m]['name'],file=M[m]['file'],genre=M[m]['genre'],reach=reach.get(m,[]),kill=kill[m]) for m in ids]),open(f'{T}/matrix-{tag}.json','w'))
shutil.rmtree(tr); shutil.rmtree(renv['TS_RS_EXPORT_DIR'],ignore_errors=True)
log('fini',round(time.time()-t),'s; tués',sum(1 for v in kill.values() if v),'/',len(ids),'atteints',sum(1 for m in ids if reach.get(m)))
