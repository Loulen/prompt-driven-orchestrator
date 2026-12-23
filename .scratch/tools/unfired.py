#!/usr/bin/env python3
"""unfired.py <file.rs>... : in the plays of a file, the inputs a node reads through an edge that did not fire (ADR-0082: a node consumes only
the branches that fired). Prints line, node, input, edge and what the source said. `?` when the condition is not one the script knows."""
import re,sys,json
def edges(g):
    out=[]
    for l in g.split('\n'):
        m=re.match(r'([\w.+-]+) -> ([\w.+-]+)(.*)$',l.strip())
        if not m: continue
        s,t,rest=m.groups(); sp=s.split('.',1); tp=t.split('.',1); w=re.search(r'when (\{.*?\})(?: because| repeated|$)',rest)
        out.append(dict(s=sp[0],sp=sp[1] if len(sp)>1 else 'out',t=tp[0],tp=tp[1] if len(tp)>1 else 'in',when=w and w[1],els=bool(re.search(r'\belse\b',rest)),raw=l.strip()))
    return out
def holds(when,fields,it):
    for f,c in json.loads(when).items():
        v=it if f=='iter' else fields.get(f.split('.')[-1])
        if not isinstance(c,dict): c={'eq':c}
        for op,x in c.items():
            if isinstance(x,str) and x.startswith('$'): return None
            try: ok={'eq':lambda:v==x,'ne':lambda:v!=x,'neq':lambda:v!=x,'gte':lambda:v>=x,'gt':lambda:v>x,'lte':lambda:v<=x,'lt':lambda:v<x,'in':lambda:v in x,'not_in':lambda:v not in x}[op]()
            except (KeyError,): return None
            except TypeError: ok=False
            if not ok: return False
    return True
def fired(E,e,fields,it):
    if e['els']:
        r=[holds(o['when'],fields,it) for o in E if o['s']==e['s'] and o['when']]
        return None if None in r else not any(r)
    return True if not e['when'] else holds(e['when'],fields,it)
n=0
for path in sys.argv[1:]:
    src=open(path).read(); consts={}; last=None
    for m in re.finditer(r'(?:const (\w+): &str = |plays(?:_\w+)?\(\s*(\w+),\s*|)(?:r#"(.*?)"#|"((?:[^"\\]|\\.)*)")',src,re.S):
        name,ref,raw,plain=m.groups(); body=raw if raw is not None else plain.replace('\\n','\n').replace('\\"','"'); at=src[:m.start(3) if raw is not None else m.start(4)].count('\n')+1
        if '\n> ' in '\n'+body.lstrip('\n') and not re.search(r'^[\w.+-]+ -> ',body,re.M):
            g=consts.get(ref,last) if ref else last
            if not g: continue
            E=edges(g); said={}; cur=None; forced=set(); started=None
            for i,l in enumerate(body.split('\n')):
                if l.startswith('> '):
                    k=re.match(r'> ([\w-]+)(?:#\d+)?(?: answers| writes)? *(\{.*\})?$',l); cur=(k[1],json.loads(k[2]) if k[2] else {}) if k else None
                    if 'force_route' in l: c=json.loads(l[2:]); forced.add((c.get('from'),c.get('target')))
                    continue
                k=re.match(r'  node_(?:auto_)?completed ([\w-]+)#(\d+)',l)
                if k: said[(k[1],int(k[2]))]=cur[1] if cur and cur[0]==k[1] else {}
                k=re.match(r'  node_started ([\w-]+)#(\d+)',l)
                if k: started=k[1],int(k[2]); continue
                k=re.match(r'     - ([\w-]+): read ([\w-]+)#(\d+)/([\w-]+)',l)
                if k and started:
                    port,s,it=k[1],k[2],int(k[3]); es=[e for e in E if e['s']==s and e['t']==started[0]]
                    es=[e for e in es if e['tp'].split('+')[0]==port or port in e['tp'].split('+')] or es
                    f=said.get((s,it),{}); own=f.get(k[4]); f={**f,**own} if isinstance(own,dict) else f
                    r=[fired(E,e,f,it) for e in es]
                    if any(x is True for x in r) or any(a==s and b==started[0] for a,b in forced): continue
                    n+=1; print(f"{path.split('/')[-1]}:{at+i} {started[0]}#{started[1]} {l.strip()} | {'?' if None in r or not r else 'NOT FIRED'} | {[e['raw'] for e in es]} | said {f}")
        elif re.search(r'^[\w.+-]+ -> ',body,re.M):
            last=body
            if name: consts[name]=body
print(n,'to look at')
