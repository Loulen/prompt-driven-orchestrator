#!/usr/bin/env python3
"""play_browser2.py <list.json> <tree (a git clone)> <out> <rust-i|front id> <minutes>. rust-i: the Rust bugs behind BUG=<id,...>, one build, shard i/2 with all of them on, then with each
reached one alone, then the red spec files without a bug. Front id: that bug built into the interface for good, whole suite, then the red spec files on a build without it."""
import glob,json,os,subprocess,sys,time
L=json.load(open(sys.argv[1]))['edits']; W=os.path.abspath(sys.argv[2]); O=os.path.abspath(sys.argv[3]); MODE=sys.argv[4]; END=time.time()+60*float(sys.argv[5]); RUST=MODE.startswith('rust-')
os.makedirs(O,exist_ok=True); E=[e for e in L if (e[1].startswith('crates/') if RUST else e[0]==MODE)]; ids=list(dict.fromkeys(e[0] for e in E)); assert E
def sh(cmd,cwd=W,env=None,log=None):
    r=subprocess.run(cmd,shell=True,cwd=cwd,env=env or os.environ,stdout=subprocess.PIPE,stderr=subprocess.STDOUT); o=r.stdout.decode(errors='replace')
    if log: open(f'{O}/{log}','w').write(o)
    return r.returncode,o
for id_,f,a,b in E:
    p=f'{W}/{f}'; s=open(p).read(); assert s.count(a)==1,f'{id_}: {s.count(a)} times in {f}'
    s=s.replace(a,b.replace('BUG',f'crate::past_bug("{id_}")' if RUST else f'pastBug("{id_}")'))
    if not RUST: s=f'import {{ pastBug }} from "{os.path.relpath(W+"/frontend/src/shared/pastBug",os.path.dirname(p))}";\n'+s
    open(p,'w').write(s)
if RUST:
    for c in {e[1].split('/src/')[0] for e in E}: open(f'{W}/{c}/src/lib.rs','a').write('''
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
else: open(f'{W}/frontend/src/shared/pastBug.ts','w').write('export function pastBug(id: string): boolean {\n  (globalThis as unknown as Record<string, string>)["__pastBug"] = id;\n  return true;\n}\n')
def build(log):
    t=time.time(); code,o=sh('cargo build -p pdo-daemon',log=log)
    if code: print('DOES NOT BUILD\n'+o[-5000:]); sys.exit(3)
    n=sum('__pastBug' in open(f,errors='replace').read() for f in glob.glob(W+'/target/debug/build/pdo-daemon-*/out/frontend-dist/**/*.js',recursive=True)); print('built in',round(time.time()-t),'s, files of the interface with the bug:',n,flush=True); return n
sh('git add -A; git commit -qm scratch'); n=build('build.txt'); assert RUST or n
def play(tag,bugs,args):
    hit=f'{O}/hit-{tag}'; os.makedirs(hit,exist_ok=True); js=f'{O}/{tag}.json'
    env=dict(os.environ,PDO_SKIP_FRONTEND_BUILD='1',CI='1',BUG_HIT=hit,PLAYWRIGHT_JSON_OUTPUT_NAME=js); env.pop('BUG',None)
    if bugs: env['BUG']=','.join(bugs)
    t=time.time(); code,o=sh(f'pnpm exec playwright test --reporter=json,line {args}',W+'/frontend',env,f'{tag}.txt'); red,n,flaky=[],0,[]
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
if RUST:
    sd=f'--shard={MODE[5:]}/2'; rs=[play('all',ids,sd)]
    for id_ in rs[0]['reached']:
        if time.time()<END: rs.append(play(id_,[id_],sd))
        else: print('no time left for',id_)
else: rs=[play(MODE,[],'')]
files=' '.join(sorted({f for r in rs for f,_ in r['red']+r['flaky']}))
if files:
    if not RUST: sh('git revert --no-edit HEAD'); assert build('build-none.txt')==0
    play('none',[],files)
print('done',flush=True)
