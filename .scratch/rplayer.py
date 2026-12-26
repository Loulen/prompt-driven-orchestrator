#!/usr/bin/env python3
"""rplayer.py <tasks.json> <tree> <out> <minutes> : past bugs in Rust, on GitHub only, on the whole Rust suite of the workspace.
tasks: {"mode": "reach" | "play", "bugs": [...], "edits": [[id, file, now, bug]...] (all compiled in, each behind BUG=<id>), "reach": {id: [test, ...]}}.
reach: one play of the whole suite without a bug, each test writes which switches it met; then two plays more without a bug, for the tests that are not stable.
A test that never meets the switch of a bug behaves the same with it: only the others are played with the bug on (stops at the first red ones), the red ones again without it, then with it."""
import gzip,json,os,re,subprocess,sys,time
T=json.load(open(sys.argv[1])); W=os.path.abspath(sys.argv[2]); O=os.path.abspath(sys.argv[3]); T0=time.time(); END=T0+60*float(sys.argv[4]); os.makedirs(O+'/raw',exist_ok=True); H='/tmp/hits'; os.makedirs(H,exist_ok=True)
crates=set()
for id_,f,a,b in T['edits']:
    p=f'{W}/{f}'; s=open(p).read()
    if s.count(a)!=1: print(id_,s.count(a),'matches in',f); sys.exit(3)
    crates.add(f.split('/src/')[0]); open(p,'w').write(s.replace(a,b.replace('BUG',f'crate::past_bug("{id_}")')))
for c in sorted(crates): open(f'{W}/{c}/src/lib.rs','a').write('''
#[doc(hidden)]
#[allow(missing_docs)]
pub fn past_bug(id: &str) -> bool {
    static MET: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    if let Ok(dir) = std::env::var("BUG_HITS") {
        let mut met = MET.lock().unwrap_or_else(|e| e.into_inner());
        if !met.iter().any(|m| m == id) {
            met.push(id.to_string());
            let var = |k: &str| std::env::var(k).unwrap_or_default();
            let who = match (var("NEXTEST_BINARY_ID"), var("NEXTEST_TEST_NAME")) {
                (b, t) if !b.is_empty() && !t.is_empty() => format!("{b} {t}"),
                _ => format!("? {}", var("NEXTEST_ATTEMPT_ID")),
            };
            let _ = std::fs::write(
                format!("{dir}/{}-{}", id.replace(':', "_"), std::process::id()),
                format!("{id}\\n{who}"),
            );
        }
    }
    std::env::var("BUG").is_ok_and(|b| b == id)
}
''')
env={k:v for k,v in os.environ.items() if not k.startswith('PDO_') and k not in('SHELL','BUG')}; env.update(PDO_SKIP_FRONTEND_BUILD='1',CARGO_TERM_COLOR='never')
def go(cmd,**e): r=subprocess.run(cmd,cwd=W,env=dict(env,**e),stdout=subprocess.PIPE,stderr=subprocess.STDOUT); return r.returncode,r.stdout.decode(errors='replace')
def say(d): open(O+'/result.jsonl','a').write(json.dumps(d)+'\n'); print(json.dumps(d)[:350],flush=True)
for c in(['cargo','build','--workspace','--examples'],['cargo','nextest','run','--workspace','--no-run']):
    code,o=go(c)
    if code: print('DOES NOT COMPILE\n'+'\n'.join(re.findall(r'(?m)^error.*(?:\n.*){0,14}',o))[:9000]); sys.exit(3)
print('built in',round(time.time()-T0),'s',go(['cargo','nextest','--version'])[1].split('\n')[0],go(['rustc','--version'])[1].strip(),flush=True)
conf=open(W+'/.config/nextest.toml').read()
def play(tag,bug,only=None,fast=False,**e):
    t=time.time(); c=f'{O}/raw/{tag}.toml'; filt=''
    if only is not None:
        by={}
        for x in only: b,n=x.split(' ',1); by.setdefault(b,[]).append(n)
        filt="default-filter = '''\n"+'\n + '.join(f'(binary_id(={b}) & ('+' + '.join(f'test(={n})' for n in ns)+'))' for b,ns in by.items())+"\n'''\n"
    open(c,'w').write(conf+f'\n[profile.sealed]\nslow-timeout = {{ period = "60s", terminate-after = 2 }}\nfail-fast = {"true" if fast else "false"}\n{filt}')
    code,o=go(['cargo','nextest','run','--workspace','--config-file',c,'--profile','sealed','--status-level','fail'],**({'BUG':bug} if bug else {}),**e); os.remove(c)
    gzip.open(f'{O}/raw/{tag}.txt.gz','wt').write(o[-400000:]); red={}
    for st,name in re.findall(r'(?m)^\s*(FAIL|SIG\w+|ABORT|TIMEOUT|LEAK-FAIL|EXECFAIL)\s+\[[^\]]*\]\s+(?:\([^)]*\)\s+)?(\S+ \S+)\s*$',o): red[name]=st
    m=re.search(r'Summary.*',o); return dict(exit=code,summary=m and re.sub(r'\s+',' ',m[0]),red=red,secs=round(time.time()-t))
if T['mode']=='reach':
    r=play('none-1',None,BUG_HITS=H); say(dict(run='none-1',**r)); reach={}
    for f in os.listdir(H):
        i,who=open(f'{H}/{f}').read().split('\n',1); m=re.match(r'^\? [^:]*:(.*?)\$(.*?)(?:[#@].*)?$',who); reach.setdefault(i,set()).add(f'{m[1]} {m[2]}' if m else who)
    json.dump({k:sorted(v) for k,v in reach.items()},open(O+'/reach.json','w')); print('reach:',len(reach),'bugs met,',{k:len(v) for k,v in sorted(reach.items())},'unknown',sum(x.startswith('? ') for v in reach.values() for x in v),flush=True)
    for k in (2,3):
        if time.time()+1.2*r['secs']<END: say(dict(run=f'none-{k}',**play(f'none-{k}',None)))
last=60
for b in T['bugs'] if T['mode']=='play' else []:
    if time.time()+max(40,1.2*last)>END: break
    t=time.time(); reach=T['reach'].get(b,[]); d=dict(bug=b,reach=len(reach),plays=[]); tag=b.replace(':','_')
    if not reach: say(dict(d,verdict='never run')); continue
    if T.get('repeat'):
        tally={}; sure={}
        for n in range(T['repeat']):
            for x in play(f'{tag}-rep{n}',b,reach)['red']: tally[x]=tally.get(x,0)+1
        for n in range(T['repeat']):
            for x in play(f'{tag}-rep{n}-without',None,reach)['red']: sure[x]=sure.get(x,0)+1
        say(dict(d,verdict='repeat',times=T['repeat'],red_with=tally,red_without=sure,secs=round(time.time()-t))); continue
    r=play(tag,b,reach,True); d['plays'].append(r); good=[]
    def confirm(r,k):
        some=sorted(r['red'])[:20]
        if not some: return []
        a=play(f'{tag}-{k}without',None,some); w=play(f'{tag}-{k}with',b,some); d['plays'].extend([a,w]); return [x for x in some if x not in a['red'] and x in w['red']]
    good=confirm(r,'')
    if r['red'] and not good: r=play(tag+'-all',b,reach); d['plays'].append(r); good=confirm(r,'all-')
    last=time.time()-t; say(dict(d,verdict='caught' if good else 'UNSURE' if any(p['red'] for p in d['plays']) else 'missed',by=good,secs=round(last)))
print('done in',round((time.time()-T0)/60,1),'min',flush=True)
