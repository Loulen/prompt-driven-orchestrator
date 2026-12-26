#!/usr/bin/env python3
"""bplayer.py <tasks.json> <tree (a git clone at the commit to play)> <out> <minutes> <old|new> : the browser tests of the tree against past bugs, one at a time, on GitHub only.
tasks: {"bugs": [id...], "edits": [[id, file, now, bug]...]}. One build of the daemon: the Rust bugs are behind BUG=<id>, the page is read from DIST_DIR; an interface bug is built into a page of its own.
old: the suite in 3 shards side by side, each on a copy of the tree with its own daemon (its own rule: one worker per daemon). new: one play with its 4 workers. No second try, stops at the first red test.
Red spec files are played again: without the bug, then with it. Caught = red twice with it, green without. Key "base": the whole suite without a bug."""
import json,os,subprocess,sys,time,shutil,threading,glob
T=json.load(open(sys.argv[1])); W=os.path.abspath(sys.argv[2]); O=os.path.abspath(sys.argv[3]); T0=time.time(); END=T0+60*float(sys.argv[4]); SIDE=sys.argv[5]; L=T['edits']; K=3 if SIDE=='old' else 1
os.makedirs(O,exist_ok=True); D='/tmp/dist'; os.makedirs(D,exist_ok=True); BIN=W+'/target/debug/pdo'
def sh(cmd,cwd,env=None,log=None,limit=None):
    p=subprocess.Popen(cmd,shell=True,cwd=cwd,env=env or os.environ,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,start_new_session=True)
    try: o,_=p.communicate(timeout=limit); c=p.returncode
    except subprocess.TimeoutExpired: os.killpg(p.pid,9); o,_=p.communicate(); c='HUNG'
    o=o.decode(errors='replace')
    if log: open(f'{O}/{log}','w').write(o[-60000:])
    return c,o
def swap(tree,f,a,b,who):
    p=f'{tree}/{f}'; s=open(p).read(); assert s.count(a)==1,f'{who}: {s.count(a)} times in {f}'; open(p,'w').write(s.replace(a,b))
rust=[e for e in L if e[1].startswith('crates/')]; front=[e for e in L if not e[1].startswith('crates/')]
for id_,f,a,b in rust: swap(W,f,a,b.replace('BUG',f'crate::past_bug("{id_}")'),id_)
for c in {e[1].split('/src/')[0] for e in rust}: open(f'{W}/{c}/src/lib.rs','a').write('''
#[doc(hidden)]
#[allow(missing_docs)]
pub fn past_bug(id: &str) -> bool {
    std::env::var("BUG").is_ok_and(|b| b == id)
}
''')
swap(W,'crates/pdo/src/spa.rs','            FrontendAssets::get(path).map(|content| content.data.into_owned())\n','            std::env::var("DIST_DIR")\n                .ok()\n                .map(|dir| std::fs::read(format!("{dir}/{path}")).ok())\n                .unwrap_or_else(|| FrontendAssets::get(path).map(|content| content.data.into_owned()))\n','page')
if SIDE=='old': swap(W,'frontend/playwright.config.ts','`cargo run -p pdo-daemon --quiet -- daemon --port ${PORT}`',"`'${process.env.THE_BIN}' daemon --port ${PORT}`",'config')
code,o=sh('cargo build -p pdo-daemon',W,log='build.txt')
if code: print('DOES NOT BUILD\n'+o[-6000:]); sys.exit(3)
sh('git add -A; git commit -qm scratch',W); print('daemon built in',round(time.time()-T0),'s',flush=True)
def vite(id_): c,o=sh('pnpm exec vite build',W+'/frontend',dict(os.environ,PDO_FRONTEND_OUT_DIR=f'{D}/{id_}'),f'vite-{id_}.txt'); return c==0 and os.path.exists(f'{D}/{id_}/index.html')
assert vite('none')
def content(d): return {os.path.relpath(f,d):open(f,'rb').read() for f in glob.glob(d+'/**/*',recursive=True) if os.path.isfile(f)}
clean=content(f'{D}/none')
for k in range(1,K): sh(f'rsync -a --exclude /target {W}/ {W}-lane{k}/',W)
def one(tag,bug,args,k):
    tree=W if k==0 else f'{W}-lane{k}'; js=f'/tmp/{tag}-{k}.json'; dist=f'{D}/{bug}' if bug and os.path.isdir(f'{D}/{bug}') else f'{D}/none'
    env=dict(os.environ,CI='1',PDO_SKIP_FRONTEND_BUILD='1',CARGO_TARGET_DIR=W+'/target',THE_BIN=BIN,PDO_E2E_BIN=BIN,PDO_E2E_PORT=str(5273+20*k),DIST_DIR=dist,PLAYWRIGHT_JSON_OUTPUT_NAME=js); env.pop('BUG',None)
    if bug: env['BUG']=bug
    c,o=sh(f'pnpm exec playwright test --retries=0 --reporter=json,line {args}',tree+'/frontend',env,f'{tag}-{k}.txt',900); red,err,n,ran=[],{},0,0
    def walk(s,file):
        nonlocal n,ran
        file=s.get('file',file)
        for sp in s.get('specs',[]):
            n+=1; st={t['status'] for t in sp['tests']}; ran+=st!={'skipped'}
            if 'unexpected' in st: red.append([file,sp['title']]); e=[(x.get('error') or {}).get('message','') for t in sp['tests'] for x in t['results']]; err[sp['title']]=(e or [''])[0][:400]
        for x in s.get('suites',[]): walk(x,file)
    try: rep=json.load(open(js)); [walk(s,None) for s in rep['suites']]; top=[e.get('message','')[:300] for e in rep.get('errors',[])]
    except Exception as e: top=[f'no report {e} '+o[-1200:]]
    sh('git worktree prune; git checkout -q -- .; git clean -fdq -e node_modules -e target',tree); return dict(red=red,err=err,tests=n,ran=ran,exit=c,errors=top)
import socket
def left():
    out=[]
    for p in [5273+20*k+i for k in range(3) for i in range(12)]:
        with socket.socket() as c:
            c.settimeout(0.3)
            if c.connect_ex(('127.0.0.1',p))==0: out.append(p)
    return out
def clear():
    # a play stopped at its first red test leaves daemons on their ports, with the bug they were started with: on this throwaway machine, all of them go before each play
    was=left()
    for x in ('/target/debug/pdo daemon','chrome-headless-shell','chromium'): subprocess.run(['pkill','-9','-f',x])
    for p in range(5273,5273+60): subprocess.run(['tmux','-L',f'pdo-{p}','kill-server'],capture_output=True)
    for d in glob.glob('/tmp/pdo-e2e-*'): shutil.rmtree(d,ignore_errors=True)
    for _ in range(40):
        if not left(): return was
        time.sleep(0.25)
    print('PORTS STILL TAKEN',left(),flush=True); sys.exit(6)
def play(tag,bug,args,shards=True):
    was=clear(); t=time.time(); n=K if shards else 1; res=[None]*n
    def go(k): res[k]=one(tag,bug,args+(f' --shard={k+1}/{K}' if shards and K>1 else ''),k)
    TH=[threading.Thread(target=go,args=(k,)) for k in range(n)]; [x.start() for x in TH]; [x.join() for x in TH]
    r=dict(red=sum((x['red'] for x in res),[]),err={a:b for x in res for a,b in x['err'].items()},tests=sum(x['tests'] for x in res),ran=sum(x['ran'] for x in res),exit=[x['exit'] for x in res],errors=sum((x['errors'] for x in res),[]),secs=round(time.time()-t),left_before=was); return r
def say(d): open(O+'/result.jsonl','a').write(json.dumps(d)+'\n'); print(json.dumps(d)[:900],flush=True)
last=200
for id_ in T['bugs']:
    if time.time()+1.25*last>END: break
    t=time.time()
    if id_=='base': say(dict(key='base',side=SIDE,verdict='base',**play('base',None,''))); last=max(150,time.time()-t); continue
    E=[e for e in front if e[0]==id_]
    if E:
        for _,f,a,b in E: swap(W,f,a,b,id_)
        lib=any(e[1]=='frontend/package.json' for e in E)
        if lib: c,o=sh('pnpm install --frozen-lockfile',W+'/frontend',log=f'install-{id_}.txt'); print('library changed',c,o[-300:],flush=True)
        ok=(not lib or c==0) and vite(id_); sh('git checkout -q -- .',W)
        if lib: assert sh('pnpm install --frozen-lockfile',W+'/frontend')[0]==0
        if not ok: say(dict(key=id_,side=SIDE,verdict='DOES NOT BUILD')); continue
        if content(f'{D}/{id_}')==clean: say(dict(key=id_,side=SIDE,verdict='SAME PAGE')); continue
    r=play(f'{id_}-first',id_,'--max-failures=1'); d=dict(key=id_,side=SIDE,plays=[r]); good=[]
    files=' '.join(sorted({f for f,_ in r['red']}))
    if files:
        a=play(f'{id_}-without',None,files,False); b=play(f'{id_}-with',id_,files,False); d['plays']+=[a,b]; good=[x for x in r['red'] if x not in a['red'] and x in b['red']]
        if not good: r=play(f'{id_}-all',id_,''); d['plays'].append(r); files=' '.join(sorted({f for f,_ in r['red']}))
        if not good and files: a=play(f'{id_}-without2',None,files,False); b=play(f'{id_}-with2',id_,files,False); d['plays']+=[a,b]; good=[x for x in r['red'] if x not in a['red'] and x in b['red']]
    v='caught' if good else 'UNSURE' if any(p['red'] or p['errors'] for p in d['plays']) else 'missed'
    say(dict(d,verdict=v,by=good,secs=round(time.time()-t))); last=time.time()-t; shutil.rmtree(f'{D}/{id_}',ignore_errors=True)
print('done in',round((time.time()-T0)/60,1),'min',flush=True)
