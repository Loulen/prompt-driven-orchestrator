#!/usr/bin/env python3
"""play.py <list.json> <tree> <out dir> <i/n> <minutes> <nextest args...> : puts sealed past bugs back in a tree, all behind BUG=<id>, builds once,
plays the suite 3 times without a bug, then once per bug of shard i/n. Every red test is then replayed alone, without the bug and with it.
Exit 3: the edits do not compile (no result). Writes <out>/result.jsonl (one line per run), <out>/raw/*.txt.gz (raw output), <out>/names.txt (tests of the suite)."""
import gzip,json,os,re,subprocess,sys,time
L=json.load(open(sys.argv[1]))['edits']; W=os.path.abspath(sys.argv[2]); O=os.path.abspath(sys.argv[3]); i,n=map(int,sys.argv[4].split('/')); END=time.time()+60*float(sys.argv[5]); X=sys.argv[6:]
SUITE=['-E',os.environ['SUITE']] if os.environ.get('SUITE') else []  # which tests of the packages are the suite
os.makedirs(O+'/raw',exist_ok=True); os.makedirs(O+'/hit',exist_ok=True); T0=time.time()
crates=set()
for id_,f,a,b in L:
    p=f'{W}/{f}'; s=open(p).read(); assert s.count(a)==1,f'{id_}: {s.count(a)} times in {f}'
    crates.add(f.split('/src/')[0]); open(p,'w').write(s.replace(a,b.replace('BUG',f'crate::past_bug("{id_}")')))
for c in crates:
    open(f'{W}/{c}/src/lib.rs','a').write('''
#[doc(hidden)]
#[allow(missing_docs)]
pub fn past_bug(id: &str) -> bool {
    let on = std::env::var("BUG").is_ok_and(|b| b == id);
    if on {
        if let Ok(dir) = std::env::var("BUG_HIT") {
            let _ = std::fs::write(format!("{dir}/{id}"), "");
        }
    }
    on
}
''')
open(O+'/nextest.toml','w').write('[profile.default]\nslow-timeout = { period = "60s", terminate-after = 2 }\nfail-fast = false\n')
env={k:v for k,v in os.environ.items() if not k.startswith('PDO_') and k not in('SHELL','BUG')}
env.update(PDO_SKIP_FRONTEND_BUILD='1',CARGO_TERM_COLOR='never',BUG_HIT=O+'/hit')
def go(cmd,bug=None):
    r=subprocess.run(cmd,cwd=W,env=dict(env,**({'BUG':bug} if bug else {})),stdout=subprocess.PIPE,stderr=subprocess.STDOUT); return r.returncode,r.stdout.decode(errors='replace')
def say(d): open(O+'/result.jsonl','a').write(json.dumps(d)+'\n'); print(json.dumps(d)[:400],flush=True)
if os.environ.get('PRE'):  # what the tests need built first, with the edits in place
    code,o=go(os.environ['PRE'].split())
    if code: print('PRE FAILED\n'+o[-6000:]); sys.exit(3)
code,o=go(['cargo','nextest','run','--no-run',*X])
if code: gzip.open(O+'/raw/build.txt.gz','wt').write(o); print('DOES NOT COMPILE\n'+'\n'.join(re.findall(r'(?m)^error.*(?:\n.*){0,14}',o))[:9000]); sys.exit(3)
print('built in',round(time.time()-T0),'s',flush=True)
code,o=go(['cargo','nextest','list','--message-format','json',*X,*SUITE]); js=json.loads(next(l for l in o.split('\n') if l.startswith('{"rust-build-meta"') or l.startswith('{"test-count"')))
names=[f'{b} {t}' for b,s in js['rust-suites'].items() for t,v in s['testcases'].items() if not v['ignored'] and v['filter-match']['status']=='matches']; open(O+'/names.txt','w').write('\n'.join(sorted(names)))
def play(tag,bug,only=()):
    t=time.time(); f=SUITE
    if only: f=['-E',' + '.join('(binary_id(=%s) & test(=%s))'%tuple(x.split(' ',1)) for x in only)]
    code,o=go(['cargo','nextest','run','--config-file',O+'/nextest.toml','--no-fail-fast','--status-level','fail',*X,*f],bug)
    gzip.open(f'{O}/raw/{tag}.txt.gz','wt').write(o)
    red={}
    for st,name in re.findall(r'(?m)^\s*(FAIL|SIG\w+|ABORT|TIMEOUT|LEAK-FAIL|EXECFAIL)\s+\[[^\]]*\]\s+(?:\([^)]*\)\s+)?(\S+ \S+)\s*$',o): red[name]=st
    m=re.search(r'Summary.*',o); return dict(run=tag,bug=bug,exit=code,summary=m and re.sub(r'\s+',' ',m[0]),red=red,secs=round(time.time()-t))
for k in (1,2,3): say(play(f'none-{k}',None))
ids=list(dict.fromkeys(l[0] for l in L))[i-1::n]
for id_ in ids:
    if time.time()>END: say(dict(run=id_,bug=id_,skipped='no time left')); continue
    r=play(id_,id_); r['reached']=os.path.exists(f'{O}/hit/{id_}'); some=sorted(r['red'])[:15]
    if some:
        r['alone_without']=play(id_+'-alone-without',None,some)['red']; r['alone_with']=play(id_+'-alone-with',id_,some)['red']
    say(r)
print('done in',round((time.time()-T0)/60),'min')
