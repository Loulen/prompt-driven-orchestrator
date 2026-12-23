"""mxdiff.py <old glob> -- <before glob> -- <now glob>: defects detected before and no more now, new ones, and what only the old suite sees."""
import json,glob,sys
a=' '.join(sys.argv[1:]).split(' -- ')
def load(g):
    r={}
    for p in g.split():
        for f in glob.glob(p):
            for m in json.load(open(f))['mutants']: r[m['key']]=(len(m['kill'])>0,m['name'].replace('crates/pdo-run/src/',''))
    return r
O,B,N=map(load,a)
K=lambda r:{k for k,v in r.items() if v[0]}
print('old',len(K(O)),'/',len(O),'| before',len(K(B)),'/',len(B),'| now',len(K(N)),'/',len(N),'| same set',set(O)==set(N),set(B)==set(N))
print('LOST since before:'); [print('  ',N.get(k,(0,'absent '+k))[1]) for k in sorted(K(B)-K(N))]
print('gained since before:',len(K(N)-K(B)))
print('ONLY the old suite:'); [print('  ',O[k][1],'' if k in N else '(absent)') for k in sorted(K(O)-K(N))]
