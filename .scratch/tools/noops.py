#!/usr/bin/env python3
"""noops.py [--fix] <file.rs>... : the commands of a play that answer `noop` though the Run got an event besides the command's own (ADR-0025 §3)."""
import re,sys
fix='--fix' in sys.argv
for p in [a for a in sys.argv[1:] if a!='--fix']:
    L=open(p).read().split('\n'); g=''; ev=[]
    for i,l in enumerate(L):
        if l.startswith('> '): g=l; ev=[]
        elif l.startswith('  answered 200') and '"noop":true' in l:
            eff=[e.strip()[:60] for e in ev if not re.match(r'  (command_issued|run_resumed|\()',e)]
            if eff:
                print(f"{p.split('/')[-1]}:{i+1} {g[:70]} | {eff}")
                if fix: L[i]='  answered 200 ?'
        elif l.startswith('  '): ev.append(l)
    if fix: open(p,'w').write('\n'.join(L))
