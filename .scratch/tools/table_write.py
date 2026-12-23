#!/usr/bin/env python3
"""table_write.py <map.py> <notes.json> <check.json> <out.md> <new dirs>... : writes the table, one section per old file. Where the tests of the map miss a
defect the old test saw, adds the fewest other new tests that see it: that is code the old test only went through."""
import sys,json,collections,re,os
a=sys.argv[:]; notes=json.load(open(a[2])); R=json.load(open(a[3])); D=a[5:]
src=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'preuve.py')).read().split('def name(f,t)')[0].split('\nseen=')[0]
import glob
def load(ds):
    d={}
    for x in ds:
        for f in glob.glob(f'{x}/**/matrix-*.json',recursive=True):
            j=json.load(open(f))
            for m in j['mutants']: d.setdefault(m['name'],set()).update(j['tests'][i][1] for i in m['kill'])
    return d
new=load(D); sh=lambda n:n.lstrip('*').split('::')[-1]; code=lambda n:'`%s`'%n
out=[]; left=[]; by=collections.OrderedDict(); used=set()
for x in R: by.setdefault(x['file'],[]).append(x)
for f,rows in by.items():
    f=f.replace('crates/pdo-run/',''); out+=[f'### `{f}` ({len(rows)})','','| Old test | Where the same thing is checked now |','| --- | --- |']
    for x in rows:
        k=x['file'].split('/')[-1][:-3]+'/'+x['test']; n=notes.get(k,notes.get(x['test'])); used|={k,x['test']}&set(notes)
        cell=''
        if isinstance(x['to'],list):
            cell=', '.join(dict.fromkeys(code(sh(t)) for t in x['to'])); miss=set(x['miss']); extra=[]
            while miss:
                c=collections.Counter(t for m in miss for t in new.get(m,())); 
                if not c: left.append((x['test'],list(miss)[:2])); break
                t=min(c,key=lambda t:(-c[t],t)); extra.append(t); miss={m for m in miss if t not in new[m]}
            if extra: cell+='; on the way '+', '.join(code(sh(t)) for t in extra)
        if n: cell=(cell+'. ' if cell and not n.startswith('=') else '')+n.lstrip('=')
        if not cell or x['state'] in('nothing seen','ask','dead') and n is None: left.append((x['file'].split('/')[-1],x['test'],x['state']))
        elif x['lost'] and n is None: left.append((x['file'].split('/')[-1],x['test'],'lost, no note'))
        out.append(f"| `{x['test']}` | {cell} |")
    out.append('')
open(a[4],'w').write('\n'.join(out)); print(len(R),'rows',len('\n'.join(out)),'characters; to settle:',len(left)); [print(' ',l) for l in left]; print('unused notes',set(notes)-used)
