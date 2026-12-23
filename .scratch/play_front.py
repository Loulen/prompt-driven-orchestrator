#!/usr/bin/env python3
"""play_front.py <list.json> <tree> <out dir> <i/n> <minutes> <vitest filter> : same as play.py for the front end. Puts sealed past bugs back, all behind pastBug("<id>")
(environment variable BUG), type-checks once, plays the filter 3 times without a bug, then once per bug of shard i/n. Every red test is replayed alone, without the bug and with it.
Exit 3: the edits do not type-check (no result)."""
import gzip,json,os,re,subprocess,sys,time
L=json.load(open(sys.argv[1]))['edits']; W=os.path.abspath(sys.argv[2]); O=os.path.abspath(sys.argv[3]); i,n=map(int,sys.argv[4].split('/')); END=time.time()+60*float(sys.argv[5]); X=sys.argv[6:]
os.makedirs(O+'/raw',exist_ok=True); os.makedirs(O+'/hit',exist_ok=True); T0=time.time(); F=W+'/frontend'; H=F+'/src/shared/pastBug.ts'
files=set()
for id_,f,a,b in L:
    p=f'{W}/{f}'; s=open(p).read(); assert s.count(a)==1,f'{id_}: {s.count(a)} times in {f}'
    files.add(p); open(p,'w').write(s.replace(a,b.replace('BUG',f'pastBug("{id_}")')))
for p in files:
    rel=os.path.relpath(H[:-3],os.path.dirname(p)); s=open(p).read(); open(p,'w').write(f'import {{ pastBug }} from "{rel}";\n'+s)
open(H,'w').write('''interface Proc { env: Record<string, string | undefined>; getBuiltinModule?: (id: string) => { writeFileSync(path: string, data: string): void } }
export function pastBug(id: string): boolean {
  const p = (globalThis as unknown as { process?: Proc }).process;
  if (p?.env.BUG !== id) return false;
  if (p.env.BUG_HIT) p.getBuiltinModule?.("node:fs").writeFileSync(`${p.env.BUG_HIT}/${id}`, "");
  return true;
}
''')
env={k:v for k,v in os.environ.items() if not k.startswith('PDO_') and k!='BUG'}; env.update(BUG_HIT=O+'/hit',NO_COLOR='1',CI='1')
def go(cmd,bug=None):
    r=subprocess.run(cmd,cwd=F,env=dict(env,**({'BUG':bug} if bug else {})),stdout=subprocess.PIPE,stderr=subprocess.STDOUT); return r.returncode,r.stdout.decode(errors='replace')
def say(d): open(O+'/result.jsonl','a').write(json.dumps(d)+'\n'); print(json.dumps(d)[:400],flush=True)
code,o=go(['pnpm','run','typecheck'])
if code: gzip.open(O+'/raw/build.txt.gz','wt').write(o); print('DOES NOT COMPILE\n'+o[-6000:]); sys.exit(3)
print('type-checked in',round(time.time()-T0),'s',flush=True)
def play(tag,bug,only=None):
    t=time.time(); J=f'{O}/raw/{tag}.json'; cmd=['pnpm','exec','vitest','run','--reporter=json','--reporter=dot',f'--outputFile.json={J}']
    if only: cmd+=[only[0],'-t','^('+'|'.join(re.escape(x) for x in only[1])+')$']
    else: cmd+=X
    code,o=go(cmd,bug); red={}; nt=None
    if os.path.exists(J):
        d=json.load(open(J)); nt=d['numTotalTests']
        for r in d['testResults']:
            f=os.path.relpath(r['name'],F); bad=[a['fullName'] for a in r['assertionResults'] if a['status']=='failed']
            for x in bad: red[f'{f} {x}']='FAIL'
            if r['status']=='failed' and not bad and not only: red[f'{f} (whole file)']='FILE'
        if tag=='none-1': open(O+'/names.txt','w').write('\n'.join(sorted(f"{os.path.relpath(r['name'],F)} {a['fullName']}" for r in d['testResults'] for a in r['assertionResults'] if a['status'] in('passed','failed'))))
        gzip.open(J+'.gz','wt').write(json.dumps(d)); os.remove(J)
        s=f"{nt} tests, {d['numPassedTests']} passed, {d['numFailedTests']} failed, {d['numPendingTests']} skipped"
    else: s='no report'
    gzip.open(f'{O}/raw/{tag}.txt.gz','wt').write(o); return dict(run=tag,bug=bug,exit=code,summary=s,red=red,secs=round(time.time()-t))
for k in (1,2,3): say(play(f'none-{k}',None))
ids=list(dict.fromkeys(l[0] for l in L))[i-1::n]
for id_ in ids:
    if time.time()>END: say(dict(run=id_,bug=id_,skipped='no time left')); continue
    r=play(id_,id_); r['reached']=os.path.exists(f'{O}/hit/{id_}'); some=[x for x,k in sorted(r['red'].items()) if k=='FAIL'][:15]
    if some:
        by={}
        for x in some: f,t=x.split(' ',1); by.setdefault(f,[]).append(t)
        r['alone_without']={}; r['alone_with']={}
        for k,(f,ts) in enumerate(by.items()):
            r['alone_without'].update(play(f'{id_}-alone-without-{k}',None,(f,ts))['red']); r['alone_with'].update(play(f'{id_}-alone-with-{k}',id_,(f,ts))['red'])
    say(r)
print('done in',round((time.time()-T0)/60),'min')
