#!/usr/bin/env python3
"""play_browser.py <list.json> <tree (a git clone)> <out> <i/n> <minutes> : puts the bugs back behind BUG=<id,id...>, builds the daemon once, plays the browser tests of shard i/n with
ALL the bugs on, then the spec files that went red: without a bug, then with each bug alone."""
import json,os,subprocess,sys,time
L=json.load(open(sys.argv[1]))['edits']; W=os.path.abspath(sys.argv[2]); O=os.path.abspath(sys.argv[3]); SH=sys.argv[4]; END=time.time()+60*float(sys.argv[5])
crates=set(); ids=list(dict.fromkeys(l[0] for l in L))
for id_,f,a,b in L:
    p=f'{W}/{f}'; s=open(p).read(); assert s.count(a)==1,f'{id_}: {s.count(a)} times in {f}'
    crates.add(f.split('/src/')[0]); open(p,'w').write(s.replace(a,b.replace('BUG',f'crate::past_bug("{id_}")')))
for c in crates: open(f'{W}/{c}/src/lib.rs','a').write('''
#[doc(hidden)]
#[allow(missing_docs)]
pub fn past_bug(id: &str) -> bool {
    let on = std::env::var("BUG").is_ok_and(|b| b.split(',').any(|b| b == id));
    if on {
        if let Ok(dir) = std::env::var("BUG_HIT") {
            let _ = std::fs::write(format!("{dir}/{id}"), "");
        }
    }
    on
}
''')
def sh(cmd,cwd=W,env=None,log=None):
    r=subprocess.run(cmd,shell=True,cwd=cwd,env=env or os.environ,stdout=subprocess.PIPE,stderr=subprocess.STDOUT); o=r.stdout.decode(errors='replace')
    if log: open(f'{O}/{log}','w').write(o)
    return r.returncode,o
sh('git commit -qam scratch')  # the specs compare the tree with HEAD
t=time.time(); code,o=sh('cargo build -p pdo-daemon',log='build.txt')
if code: print('DOES NOT BUILD\n'+o[-5000:]); sys.exit(3)
print('built in',round(time.time()-t),'s',flush=True)
def play(tag,bugs,args):
    hit=f'{O}/hit-{tag}'; os.makedirs(hit,exist_ok=True); js=f'{O}/{tag}.json'
    env=dict(os.environ,PDO_SKIP_FRONTEND_BUILD='1',CI='1',BUG_HIT=hit,PLAYWRIGHT_JSON_OUTPUT_NAME=js); env.pop('BUG',None)
    if bugs: env['BUG']=','.join(bugs)
    t=time.time(); code,o=sh(f'pnpm exec playwright test --reporter=json,line {args}',W+'/frontend',env,f'{tag}.txt')
    red,n,flaky=[],0,[]
    def walk(s,file):
        nonlocal n
        file=s.get('file',file)
        for sp in s.get('specs',[]):
            n+=1; st={t['status'] for t in sp['tests']}
            if 'unexpected' in st: red.append([file,sp['title']])
            elif 'flaky' in st: flaky.append([file,sp['title']])
        for c in s.get('suites',[]): walk(c,file)
    try:
        for s in json.load(open(js))['suites']: walk(s,None)
    except Exception as e: print('no report',e,o[-2500:])
    r=dict(run=tag,bugs=bugs,exit=code,tests=n,red=red,flaky=flaky,reached=sorted(os.listdir(hit)),secs=round(time.time()-t)); open(O+'/result.jsonl','a').write(json.dumps(r)+'\n'); print(json.dumps(r)[:3000],flush=True); return r
r=play('all',ids,f'--shard={SH}'); files=' '.join(sorted({f for f,_ in r['red']+r['flaky']}))
if files:
    play('none',[],files)
    for id_ in r['reached']:
        if time.time()<END: play(id_,[id_],files)
print('done',flush=True)
