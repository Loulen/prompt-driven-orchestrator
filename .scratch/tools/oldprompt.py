#!/usr/bin/env python3
"""oldprompt.py [from:to] [max chars] : the tests #1205 takes out (on main, not in the `prompt` tree), text squeezed."""
import subprocess,re,sys,os
W=os.path.expanduser('~/.cache/acogni-perf/tests/prompt')
g=lambda *a:subprocess.run(['git','-C',W,*a],capture_output=True,text=True).stdout
files=[f for f in g('ls-tree','-r','--name-only','origin/main','crates/pdo-run/src/application/node').split() if f.endswith('.rs')]
new=set(re.findall(r'fn (\w+)\(',''.join(g('show','HEAD:'+f) for f in g('ls-tree','-r','--name-only','HEAD','crates/pdo-run/src/application/node').split() if f.endswith('.rs'))))
out=[]
for f in files:
    s=g('show','origin/main:'+f)
    for m in re.finditer(r'\n([ \t]*)#\[(?:tokio::)?test[^\]]*\]\n(?:[ \t]*#\[[^\n]*\n)*[ \t]*(?:async )?fn (\w+)\(\)[^{]*\{',s):
        if m[2] in new: continue
        j=s.index('\n'+m[1]+'}\n',m.end()); out.append((f.split('node/')[1],m[2],re.sub(r'\s+',' ',re.sub(r'(?m)^\s*//.*$','',s[m.end():j]))))
a,b=(sys.argv[1].split(':') if len(sys.argv)>1 else ('0','999')); lim=int(sys.argv[2]) if len(sys.argv)>2 else 1500
print(len(out),sum(len(x[2]) for x in out))
for i,(f,t,x) in list(enumerate(out))[int(a):int(b)]: print(f'## {i} {f} {t}\n{x[:lim]}')
