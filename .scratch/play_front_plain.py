#!/usr/bin/env python3
"""play_front_plain.py <list.json> <tree> <out dir> <i/n> <minutes> <vitest filters> : past bugs without a switch, for the interface. One bug at a time is written in the tree,
the filters are played, the files are put back. First 3 plays without a bug. Every red test (15 at most) is replayed alone, without the bug then with it.
A play that lasts more than 5 times the longest play without a bug (3 minutes at least) is stopped: written HUNG, never counted as caught by itself.
Exit 3: an edit does not match once (no result)."""
import gzip,json,os,re,signal,subprocess,sys,time
L=json.load(open(sys.argv[1]))['edits']; W=os.path.abspath(sys.argv[2]); O=os.path.abspath(sys.argv[3]); i,n=map(int,sys.argv[4].split('/')); T0=time.time(); END=T0+60*float(sys.argv[5]); X=sys.argv[6:]
os.makedirs(O+'/raw',exist_ok=True); F=W+'/frontend'; ORIG={}; EDITS={}
for id_,f,a,b in L:
    p=f'{W}/{f}'
    if p not in ORIG: ORIG[p]=open(p,encoding='utf8',newline='').read()
    t=EDITS.setdefault(id_,{}); s=t.get(p,ORIG[p])
    if s.count(a)!=1: print(f'{id_}: {s.count(a)} matches in {f}'); sys.exit(3)
    t[p]=s.replace(a,b)
def write(p,s): open(p,'w',encoding='utf8',newline='').write(s)
def put(id_): [write(p,s) for p,s in EDITS[id_].items()]
def back(): [write(p,s) for p,s in ORIG.items() if open(p,encoding='utf8',newline='').read()!=s]
env={k:v for k,v in os.environ.items() if not k.startswith('PDO_') and k!='BUG'}; env.update(NO_COLOR='1',CI='1'); LIMIT=[1500]
def go(cmd):
    p=subprocess.Popen(cmd,cwd=F,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,start_new_session=True)
    try: o,_=p.communicate(timeout=LIMIT[0]); return p.returncode,o.decode(errors='replace')
    except subprocess.TimeoutExpired: os.killpg(p.pid,signal.SIGKILL); o,_=p.communicate(); return 'HUNG',o.decode(errors='replace')
def say(d): open(O+'/result.jsonl','a').write(json.dumps(d)+'\n'); print(json.dumps(d)[:400],flush=True)
def play(tag,bug,only=None):
    t=time.time(); J=f'{O}/raw/{tag}.json'; cmd=['pnpm','exec','vitest','run','--reporter=json','--reporter=dot',f'--outputFile.json={J}']
    if only: cmd+=[only[0],'-t','^('+'|'.join(re.escape(x) for x in only[1])+')$']
    else: cmd+=X
    back()
    if bug: put(bug)
    try: code,o=go(cmd)
    finally: back()
    red={}
    if os.path.exists(J):
        d=json.load(open(J))
        for r in d['testResults']:
            f=os.path.relpath(r['name'],F); bad=[a['fullName'] for a in r['assertionResults'] if a['status']=='failed']
            for x in bad: red[f'{f} {x}']='FAIL'
            if r['status']=='failed' and not bad and not only: red[f'{f} (whole file)']='FILE'
        if tag=='none-1': write(O+'/names.txt','\n'.join(sorted(f"{os.path.relpath(r['name'],F)} {a['fullName']}" for r in d['testResults'] for a in r['assertionResults'] if a['status'] in('passed','failed'))))
        s=f"{d['numTotalTests']} tests, {d['numPassedTests']} passed, {d['numFailedTests']} failed, {d['numPendingTests']} skipped"
        gzip.open(J+'.gz','wt').write(json.dumps(d)); os.remove(J)
    else: s='no report'
    gzip.open(f'{O}/raw/{tag}.txt.gz','wt').write(o); return dict(run=tag,bug=bug,exit=code,summary=s,red=red,secs=round(time.time()-t))
base=[play(f'none-{k}',None) for k in (1,2,3)]; [say(r) for r in base]; LIMIT[0]=max(180,5*max(r['secs'] for r in base))
ids=list(dict.fromkeys(l[0] for l in L))[i-1::n]
for id_ in ids:
    if time.time()>END: say(dict(run=id_,bug=id_,skipped='no time left')); continue
    r=play(id_,id_); some=[x for x,k in sorted(r['red'].items()) if k=='FAIL'][:15]
    if some:
        by={}
        for x in some: f,t=x.split(' ',1); by.setdefault(f,[]).append(t)
        r['alone_without']={}; r['alone_with']={}
        for k,(f,ts) in enumerate(by.items()):
            r['alone_without'].update(play(f'{id_}-alone-without-{k}',None,(f,ts))['red']); r['alone_with'].update(play(f'{id_}-alone-with-{k}',id_,(f,ts))['red'])
    say(r)
print('done in',round((time.time()-T0)/60),'min')
