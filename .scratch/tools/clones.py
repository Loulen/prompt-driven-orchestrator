"""tests dont le corps est quasi identique à un voisin du même fichier, une fois les littéraux gommés : variantes à paramétrer"""
import re,sys,os,collections,glob
def norm(b):
    b=re.sub(r'//[^\n]*','',b); b=re.sub(r'r#".*?"#','S',b,flags=re.S); b=re.sub(r'"(?:\\.|[^"\\])*"|`[^`]*`|\'(?:\\.|[^\'\\])*\'','S',b,flags=re.S); b=re.sub(r'\b\d[\w.]*','0',b)
    return re.findall(r'\w+|[^\w\s]',b)
def rust(src):
    for m in re.finditer(r'#\[(?:tokio::)?test[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*(?:async )?fn (\w+)\([^)]*\)[^{]*\{',src):
        yield m.group(1),body(src,m.end()-1)
def ts(src):
    for m in re.finditer(r'\n(\s*)(?:it|test)\(\s*("(?:\\.|[^"\\])*"|`[^`]*`|\'[^\']*\')\s*,',src):
        e=src.find('\n'+m.group(1)+'});',m.end()); yield m.group(2),src[m.end():e if e>0 else m.end()+2000]
def body(s,i):
    d=0;j=i
    while j<len(s):
        if s.startswith('r#"',j): j=s.find('"#',j)+2; continue
        c=s[j]
        if c=='"':
            j+=1
            while s[j]!='"': j+=2 if s[j]=='\\' else 1
        elif c=='{': d+=1
        elif c=='}':
            d-=1
            if d==0: return s[i:j+1]
        j+=1
    return s[i:]
def sh(t): return set(tuple(t[i:i+4]) for i in range(max(1,len(t)-3)))
tot=collections.defaultdict(lambda:[0,0,0])
for root in sys.argv[1:]:
    files=[f for p in ('**/*.rs','**/*.test.ts','**/*.test.tsx') for f in glob.glob(root+'/'+p,recursive=True) if 'node_modules' not in f]
    n=v=mt=0
    for f in files:
        s=open(f).read()
        try: ts_=[(a,sh(norm(b))) for a,b in (rust(s) if f.endswith('.rs') else ts(s))]
        except IndexError: continue
        reps=[]
        for a,g in ts_:
            n+=1
            if any(len(g&r)/len(g|r)>=0.8 for r in reps): v+=1
            else: reps.append(g)
    print(f"{root:60} {n:5} tests, {v:4} variantes d'un voisin ({v/max(n,1):.0%})")
