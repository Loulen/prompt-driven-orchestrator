#!/usr/bin/env python3
"""noops2.py <file.rs>... : commands answered `noop` though the status of the Run changed (parked, then running)."""
import re,sys
for p in sys.argv[1:]:
    L=open(p).read().split('\n'); g='';gl=0; prev='running'; cur='running'; no=None
    def close():
        if no and cur!=prev: print(f"{p.split('/')[-1]}:{no} {g[:80]} | {prev} -> {cur}")
    for i,l in enumerate(L):
        if l.startswith('> '):
            close(); prev=cur if g else 'running'; g=l; cur='running'; no=None
            if l=='> launch': prev='running'
        elif re.match(r'  \((\w+)\)$',l): cur=l.strip()
        elif l.startswith('  answered 200') and '"noop":true' in l: no=i+1
        elif l.startswith('"#'): close(); g='';prev=cur='running';no=None
