#!/usr/bin/env python3
"""mutfile.py : mêmes défauts, dans le code que suit un fichier de crates/pdo/tests, vus par l'ancien fichier et par le nouveau.
Tout tient dans un seul binaire (un interrupteur par défaut). À lancer sous le verrou. Sortie : matrix-<TAG>.json"""
import json,os,re,shutil,subprocess,sys,time,concurrent.futures as cf
B=os.path.expanduser('~/.cache/acogni-perf'); T=B+'/tests/tools'; SRC=B+'/tests/core'; TAG=os.environ.get('TAG','rsp'); W=B+f'/tests/mut/core-{TAG}'
OLD,NEW=os.environ.get('MODS','run_scoped_avant,run_scoped_pipeline').split(',')
SEL=json.loads(os.environ.get('SEL','null')) or [('pdo-run','MUTANT_ID',['application/run_pipeline/*.rs','application/pipeline_modified.rs','application/create_run/pipeline_copy.rs']),('pdo-pipeline','MUTANT_ID_B',['adapters/watcher/*.rs'])]
env=dict(os.environ,CARGO_TARGET_DIR=B+'/target',PDO_SKIP_FRONTEND_BUILD='1',CARGO_TERM_COLOR='never',RUSTUP_TOOLCHAIN='stable',RUSTC_WRAPPER='',PATH=B+'/daemon/outils/gnu:'+os.environ['PATH'])
for k in list(env):
    if k.startswith('PDO_') and k!='PDO_SKIP_FRONTEND_BUILD': env.pop(k)
def log(*a): print(time.strftime('%H:%M:%S'),*a,flush=True)
exe=f'{T}/schemata/target/release/schemata'
def poser():
    shutil.rmtree(W,ignore_errors=True); os.makedirs(W)
    subprocess.run(f'(cd {SRC} && git ls-files -z --cached --others --exclude-standard | tar c --null -T - --ignore-failed-read) 2>/dev/null | tar x -C {W}',shell=True)
    M={}
    for pkg,var,files in SEL:
        a=[]; [a.extend(['-f',f'crates/{pkg}/src/{f}']) for f in files]
        l=subprocess.run([T+'/bin/cargo-mutants','mutants','--list','--json','-p',pkg]+a,cwd=W,capture_output=True,text=True,check=True).stdout
        mj=f'{T}/mutants-{TAG}-{pkg}.json'; open(mj,'w').write(l); M[pkg]=json.loads(l)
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
        for s in j['message']['spans']:
            for pkg in M:
                reg=json.load(open(f'{T}/regions-{TAG}-{pkg}.json')); f=next((k for k in reg if k!='__used' and s['file_name'].endswith(k) or k.endswith(s['file_name'])),None)
                if f:
                    c=[r for r in reg[f] if r[0]<=s['byte_start'] and r[1]>=s['byte_end']]
                    if c: bad[pkg]|=set(min(c,key=lambda r:r[1]-r[0])[2])
    log('compilation refusée',{k:len(v) for k,v in bad.items()},round(time.time()-t0),'s')
    if not any(bad.values()): print(p.stderr[-3000:]); sys.exit(1)
    for k,v in bad.items(): open(f'{T}/dropped-{TAG}-{k}.txt','a').write(''.join(f'{i}\n' for i in v))
path=None if PHASE=='run' else [json.loads(l)['executable'] for l in p.stdout.splitlines() if '"executable":"' in l and '"name":"it"' in l][-1]
if PHASE=='build':
    b=f'{T}/bin/it-{TAG}'; shutil.copy(path,b); json.dump(dict(M=M,path=b),open(ETAT,'w')); log('binaire',round(time.time()-t0),'s'); sys.exit()
if PHASE=='run': e=json.load(open(ETAT)); M,path=e['M'],e['path']
def run(mod,var=None,i=None,trace=None):
    e=dict(env,CARGO_MANIFEST_DIR=W+'/crates/pdo'); 
    if var: e[var]=str(i)
    if trace: e.update({f'{v}':str(2**32-2) for _,v,_ in SEL}); e.update({f'{v}_TRACE':f'{trace}.{k}' for k,v,_ in SEL})
    s=time.time()
    try: o=subprocess.run([path,mod+'::','--test-threads','12'],cwd=W+'/crates/pdo',env=e,capture_output=True,text=True,timeout=90,errors='replace').stdout
    except subprocess.TimeoutExpired as x: o=(x.stdout or b'').decode(errors='replace')
    r=dict(re.findall(r'^test \w+::(\S+) \.\.\. (\w+)',o,re.M)); return r,o,time.time()-s
used={pkg:set(json.load(open(f'{T}/regions-{TAG}-{pkg}.json'))['__used'])-set(map(int,open(f'{T}/dropped-{TAG}-{pkg}.txt').read().split())) for pkg in M}
reach={}
for mod in (OLD,NEW):
    tr=f'{T}/trace-{TAG}-{mod}'; [os.path.exists(f'{tr}.{k}') and os.remove(f'{tr}.{k}') for k in M]
    r,o,d=run(mod,trace=tr); log(mod,'sans défaut',r,round(d,1),'s')
    reach[mod]={k:(set(map(int,open(f'{tr}.{k}').read().split())) if os.path.exists(f'{tr}.{k}') else set()) for k in M}
todo=[(pkg,var,i) for pkg,var,_ in SEL for i in sorted(used[pkg]) if i in reach[OLD][pkg]|reach[NEW][pkg]]
res=json.load(open(f'{T}/matrix-{TAG}.json')) if PHASE=='run' and os.path.exists(f'{T}/matrix-{TAG}.json') else []
log(len(todo),'défauts atteints sur',sum(map(len,used.values())),'déjà faits',len(res)); fait={(r['pkg'],r['id']) for r in res}; todo=[x for x in todo if (x[0],x[2]) not in fait]
def one(x):
    if time.time()-t0>500: return None
    pkg,var,i=x; out=dict(pkg=pkg,id=i,name=M[pkg][i]['name'])
    for k,mod in (('avant',OLD),('apres',NEW)):
        r,o,d=run(mod,var,i); red=[t for t,v in r.items() if v!='ok']
        out[k]=dict(vu=bool(red) or not r,rouges=red,atteint=i in reach[mod][pkg],message=(re.findall(r'panicked at [^\n]*\n([^\n]*)',o) or [''])[0][:200])
    return out
with cf.ThreadPoolExecutor(int(os.environ.get('J','4'))) as ex:
    for r in ex.map(one,todo):
        if r is None: continue
        res.append(r); json.dump(res,open(f'{T}/matrix-{TAG}.json','w'),ensure_ascii=False,indent=1)
        log('vu avant' if r['avant']['vu'] else 'non vu   ','vu après' if r['apres']['vu'] else 'non vu  ',r['name'],'|',r['apres']['message'][:90])
log('avant',sum(r['avant']['vu'] for r in res),'après',sum(r['apres']['vu'] for r in res),'sur',len(res),'; durée',round(time.time()-t0),'s')
