#!/usr/bin/env python3
"""ends.py <file.rs>... : in the plays of a file, (1) the Runs that end while a node of the graph was neither started nor skipped (CONTEXT.md: the
branches not taken are marked), (2) the plays that stop on a `running` Run with no node alive, (3) a stop or a kill of a script."""
import re,sys,json
for path in sys.argv[1:]:
    src=open(path).read(); consts={}; last=None
    for m in re.finditer(r'(?:const (\w+): &str = |plays(?:_\w+)?\(\s*(\w+),\s*|)(?:r#"(.*?)"#|"((?:[^"\\]|\\.)*)")',src,re.S):
        name,ref,raw,plain=m.groups(); body=raw if raw is not None else plain.replace('\\n','\n').replace('\\"','"'); at=src[:m.start(3) if raw is not None else m.start(4)].count('\n')+1
        if '\n> ' in '\n'+body.lstrip('\n') and not re.search(r'^[\w.+-]+ -> ',body,re.M):
            g=consts.get(ref,last) if ref else last
            if not g: continue
            ids=set(); od=set(); ctl=set(); scripts=set()
            for l in g.split('\n'):
                k=re.match(r'([\w-]+)[\w.+-]* -> ([\w-]+)',l.strip()); ids|=set(k.groups()) if k else set()
                k=re.match(r'node (\{.*\})',l.strip())
                if k:
                    d=json.loads(k[1]); ids.add(d['id']); d.get('on_demand') and od.add(d['id']); d.get('type') in('switch','loop','start','end') and ctl.add(d['id']); d.get('type')=='script' and scripts.add(d['id'])
            alive=set(); met=set(); lines=body.rstrip().split('\n'); ended=None; status='running'
            for i,l in enumerate(lines):
                if l.startswith('> '):
                    status='running'
                    if re.search('stop|kill',l) and any(s in l for s in scripts): print(f"{path.split('/')[-1]}:{at+i} SCRIPT stopped: {l}")
                k=re.match(r'  node_(\w+) ([\w-]+)(?:#(\d+))?',l)
                if k:
                    e,n=k[1],k[2]; met.add(n)
                    if e in('started','waiting','awaiting_user'): alive.add(n)
                    elif e in('completed','failed','stopped','interrupted','auto_completed','invalidated','stale'): alive.discard(n)
                k=re.match(r'  \((\w+)\)$',l)
                if k: status=k[1]
                if re.match(r'  run_(completed|halted)',l): ended=(i,l,set(met))
                if re.match(r'  run_|  command_issued \{"command":"reopen',l) and not re.match(r'  run_(completed|halted)',l): pass
            if ended:
                miss=ids-ended[2]-od-ctl-{'start','end'}
                # a skip written after the end counts
                miss={x for x in miss if not any(re.match(rf'  node_completed {re.escape(x)}#',l) for l in lines)}
                if miss: print(f"{path.split('/')[-1]}:{at+ended[0]} ENDS with {sorted(miss)} never marked | {ended[1].strip()[:90]}")
            if status=='running' and not alive: print(f"{path.split('/')[-1]}:{at+len(lines)-1} STOPS running, nothing alive | last: {[l for l in lines if l.startswith('> ')][-1][:90]}")
        elif re.search(r'^[\w.+-]+ -> ',body,re.M):
            last=body
            if name: consts[name]=body
