#!/usr/bin/env python3
"""gone.py <tree> <base ref> <head ref> <out.json> : the tests of pdo-run that base has and head has not, as [file, test]. A test that only moved to
another file under the same name is not gone."""
import subprocess,re,sys,json,collections
t,b,h,o=sys.argv[1:]
def tests(ref):
    r=collections.defaultdict(list)
    g=subprocess.run(['git','-C',t,'grep','-n','-A6','-E',r'^\s*#\[(tokio::)?test(\(.*\))?\]',ref,'--','crates/pdo-run'],capture_output=True,text=True).stdout
    f=None
    for block in g.split('\n--\n'):
        cur=None
        for l in block.split('\n'):
            m=re.match(r'[^:]+:(crates/[^:]*?\.rs)[:-]\d+[:-](.*)',l)
            if not m: continue
            if re.match(r'\s*#\[(tokio::)?test',m[2]): cur=m[1]; continue
            n=re.match(r'\s*(?:pub )?(?:async )?fn (\w+)',m[2])
            if cur and n: r[n[1]].append(cur); cur=None
    return r
B,H=tests(b),tests(h); gone=[]
for n,fs in B.items():
    left=list(H.get(n,[]))
    for f in fs:
        if f in left: left.remove(f)
    k=[f for f in fs if f not in H.get(n,[])]
    for f in k[len(left):] if len(left)<len(k) else []: gone.append([f,n])
gone.sort(); json.dump(gone,open(o,'w'),indent=0)
nb,nh=sum(map(len,B.values())),sum(map(len,H.values())); print(nb,'->',nh,'gone',len(gone),'new',nh-nb+len(gone)); print(collections.Counter(f.replace('crates/pdo-run/','') for f,_ in gone).most_common())
