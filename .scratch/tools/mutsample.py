#!/usr/bin/env python3
"""mutfile.py : mêmes défauts, dans le code que suit un fichier de crates/pdo/tests, vus par l'ancien fichier et par le nouveau.
Tout tient dans un seul binaire (un interrupteur par défaut). À lancer sous le verrou. Sortie : matrix-<TAG>.json"""
import random,json,os,re,shutil,subprocess,sys,time,concurrent.futures as cf
B=os.path.expanduser('~/.cache/acogni-perf')
if os.environ.get('PHASE')=='run' and not os.path.exists(B+'/tests/tools/etat-'+os.environ.get('TAG','rsp')+'.json'): subprocess.run(['bash',B+'/tests/tools/check-run.sh']); sys.exit('no binary yet: compiled the run tree instead')
T=B+'/tests/tools'; SRC=os.path.expanduser(os.environ.get('SRC',B+'/tests/mut/src-rsp2')); TAG=os.environ.get('TAG','rsp'); W=B+f'/tests/mut/core-{TAG}'
OLD,NEW=os.environ.get('MODS','run_scoped_avant,run_scoped_pipeline').split(',')
SEL=json.loads(os.environ.get('SEL','null')) or [('pdo-run','MUTANT_ID',['application/run_pipeline/*.rs','application/pipeline_modified.rs','application/create_run/pipeline_copy.rs']),('pdo-pipeline','MUTANT_ID_B',['adapters/watcher/*.rs'])]
FRACTION=float(os.environ.get('FRACTION','0.35'))
env=dict(os.environ,CARGO_TARGET_DIR=B+'/verif/tests-mut',CARGO_BUILD_JOBS=os.environ.get('JOBS','4'),PDO_SKIP_FRONTEND_BUILD='1',CARGO_TERM_COLOR='never',RUSTUP_TOOLCHAIN='stable',RUSTC_WRAPPER='',PATH=B+'/verif/bin:'+B+'/daemon/outils/gnu:'+os.path.expanduser('~/.cargo/bin')+':/usr/local/bin:/usr/bin:/bin'); env.pop('SHELL',None)
for k in list(env):
    if k.startswith('PDO_') and k!='PDO_SKIP_FRONTEND_BUILD': env.pop(k)
def log(*a): print(time.strftime('%H:%M:%S'),*a,flush=True)
exe=f'{T}/schemata/target/release/schemata'
def poser():
    shutil.rmtree(W,ignore_errors=True); os.makedirs(W)
    subprocess.run(f'rsync -a --exclude target --exclude node_modules --exclude .git --exclude .scratch {SRC}/ {W}/',shell=True)
    M={}
    for pkg,var,files in SEL:
        a=[]; [a.extend(['-e',f'crates/{pkg}/src/{f}']) for f in files]
        l=subprocess.run([T+'/bin/cargo-mutants','mutants','--list','--json','-p',pkg]+a,cwd=W,capture_output=True,text=True,check=True).stdout
        L0=[m for m in json.loads(l) if 'adapters/cli' not in m['file']]; k=round(len(L0)*FRACTION); random.seed(f'{TAG}-{pkg}'); pick=sorted(random.sample(range(len(L0)),k)); s0,s1=map(int,os.environ.get('SHARD','0/1').split('/')); pick=pick[s0::s1]; L0=[L0[i] for i in pick]
        mj=f'{T}/mutants-{TAG}-{pkg}.json'; json.dump(L0,open(mj,'w')); M[pkg]=L0
        d=f'{T}/dropped-{TAG}-{pkg}.txt'; open(d,'a').close()
        subprocess.run([exe,mj,W,f'crates/{pkg}',d,f'{T}/regions-{TAG}-{pkg}.json'],check=True)
        L=f'{W}/crates/{pkg}/src/lib.rs'; s=open(L).read(); assert '"MUTANT_ID"' in s; s=s.replace('"MUTANT_ID"',f'"{var}"').replace('"MUTANT_TRACE"',f'"{var}_TRACE"'); open(L,'w').write(s)
    return M
t0=time.time(); ETAT=f'{T}/etat-{TAG}.json'; PHASE=os.environ.get('PHASE','')
while PHASE!='run':
    M=poser(); log({k:len(v) for k,v in M.items()},'défauts')
    p=subprocess.run(['cargo','test','--no-run','-p','pdo-daemon','--test','it','--message-format=json'],cwd=W,env=env,capture_output=True,text=True)
    if p.returncode==0: break
    bad={k:set() for k in M}
    for l in p.stdout.splitlines():
        try: j=json.loads(l)
        except ValueError: continue
        if j.get('reason')!='compiler-message' or j['message']['level']!='error': continue
        if not j['message']['spans']: continue
        hit={k:len(v) for k,v in bad.items()}
        for s in j['message']['spans']:
            for pkg in M:
                reg=json.load(open(f'{T}/regions-{TAG}-{pkg}.json')); f=next((k for k in reg if k!='__used' and s['file_name'].endswith(k) or k.endswith(s['file_name'])),None)
                if f:
                    c=[r for r in reg[f] if r[0]<=s['byte_start'] and r[1]>=s['byte_end']]
                    if c: bad[pkg]|=set(min(c,key=lambda r:r[1]-r[0])[2])
        if hit=={k:len(v) for k,v in bad.items()}: # a replaced body: its number is in the message
            for pkg in M:
                if any(f'crates/{pkg}/' in s['file_name'] for s in j['message']['spans']): bad[pkg]|=set(map(int,re.findall(r'__mutants::on\((\d+)\)',j['message']['rendered'])))
    log('compilation refusée',{k:len(v) for k,v in bad.items()},round(time.time()-t0),'s')
    if not any(bad.values()): print('\n'.join(j['message']['rendered'] for j in (json.loads(l) for l in p.stdout.splitlines() if l.startswith('{')) if j.get('reason')=='compiler-message' and j['message']['level']=='error')[:6000],p.stderr[-1500:]); sys.exit(1)
    for k,v in bad.items(): open(f'{T}/dropped-{TAG}-{k}.txt','a').write(''.join(f'{i}\n' for i in v))
path=None if PHASE=='run' else [json.loads(l)['executable'] for l in p.stdout.splitlines() if '"executable":"' in l and '"name":"it"' in l][-1]
if PHASE=='build':
    b=f'{T}/bin/it-{TAG}'; shutil.copy(path,b); json.dump(dict(M=M,path=b),open(ETAT,'w')); log('binaire',round(time.time()-t0),'s'); sys.exit()
if PHASE=='run': e=json.load(open(ETAT)); M,path=e['M'],e['path']
def run(mod,var=None,i=None,trace=None,tests=None):
    e=dict(env,CARGO_MANIFEST_DIR=W+'/crates/pdo')
    if var: e[var]=str(i)
    if trace: e.update({v:str(2**32-2) for _,v,_ in SEL}); e.update({f'{v}_TRACE':f'{trace}.{k}' for k,v,_ in SEL})
    a=[f'{mod}::{t}' for t in tests]+['--exact'] if tests else [mod+'::']
    s=time.time()
    p=subprocess.Popen([path,*a,'--test-threads',os.environ.get('TT','6')],cwd=W+'/crates/pdo',env=e,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,errors='replace',start_new_session=True)
    try: o,_=p.communicate(timeout=75)
    except subprocess.TimeoutExpired:
        os.killpg(p.pid,9); o,_=p.communicate(); o+='\npanicked at timeout\ntoo long\n'; return dict(re.findall(r'^test \w+::(\S+) \.\.\. (\w+)',o,re.M))|{'too long':'FAILED'},o,time.time()-s
    r=dict(re.findall(r'^test \w+::(\S+) \.\.\. (\w+)',o,re.M)); return r,o,time.time()-s
used={pkg:set(json.load(open(f'{T}/regions-{TAG}-{pkg}.json'))['__used'])-set(map(int,open(f'{T}/dropped-{TAG}-{pkg}.txt').read().split())) for pkg in M}
RF=f'{T}/reach-{TAG}.json'
if not os.path.exists(RF):
    reach={}
    for mod in (OLD,NEW):
        r,o,d=run(mod); log(mod,'sans défaut',r,round(d,1),'s'); assert r and all(v=='ok' for v in r.values()),o[-3000:]
        reach[mod]={}
        for t in r:
            tr=f'{T}/trace-{TAG}'; [os.path.exists(f'{tr}.{k}') and os.remove(f'{tr}.{k}') for k in M]
            run(mod,trace=tr,tests=[t]); reach[mod][t]={k:(sorted(set(map(int,open(f'{tr}.{k}').read().split()))) if os.path.exists(f'{tr}.{k}') else []) for k in M}
    json.dump(reach,open(RF,'w'))
reach=json.load(open(RF)); S={m:{t:{k:set(v) for k,v in x.items()} for t,x in reach[m].items()} for m in reach}
by=lambda mod,pkg,i:[t for t,x in S[mod].items() if i in x[pkg]]
todo=[(pkg,var,i) for pkg,var,_ in SEL for i in sorted(used[pkg]) if by(OLD,pkg,i) or by(NEW,pkg,i)]; random.seed(1); random.shuffle(todo)
MF=f'{T}/matrix-{TAG}.json'; res=json.load(open(MF)) if os.path.exists(MF) else []
log(len(todo),'défauts atteints sur',sum(map(len,used.values())),'déjà faits',len(res)); fait={(r['pkg'],r['id']) for r in res}; todo=[x for x in todo if (x[0],x[2]) not in fait]
def one(x):
    if time.time()-t0>470: return None
    pkg,var,i=x; out=dict(pkg=pkg,id=i,name=M[pkg][i]['name'])
    for k,mod in (('avant',OLD),('apres',NEW)):
        ts=by(mod,pkg,i)
        if not ts: out[k]=dict(vu=False,rouges=[],atteint=False,message=''); continue
        r,o,d=run(mod,var,i,tests=ts); red=[t for t in ts if r.get(t)!='ok']
        out[k]=dict(vu=bool(red),rouges=red,atteint=True,message=(re.findall(r'panicked at [^\n]*\n([^\n]*)',o) or [''])[0][:200])
    return out
with cf.ThreadPoolExecutor(int(os.environ.get('J','4'))) as ex:
    for r in ex.map(one,todo):
        if r is None: continue
        res.append(r); json.dump(res,open(MF,'w'),ensure_ascii=False,indent=1)
log('avant',sum(r['avant']['vu'] for r in res),'après',sum(r['apres']['vu'] for r in res),'sur',len(res),'reste',len(todo)-sum((x[0],x[2]) in {(r['pkg'],r['id']) for r in res} for x in todo),'; durée',round(time.time()-t0),'s')
