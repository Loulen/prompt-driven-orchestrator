#!/usr/bin/env python3
"""old_show.py <ev.json> <tree with the old code> <regex on file> : what the deleted tests check, without their scaffolding (comments, asserts, literals)."""
import json,re,sys
ev,tree,rx=sys.argv[1:4]; skip=set(sys.argv[4].split(',')) if len(sys.argv)>4 else set()
for x in json.load(open(ev)):
    f,t=x['file'],x['test']
    if not re.search(rx,f) or t in skip: continue
    s=open(f'{tree}/{f}').read(); m=re.search(r'\n([ \t]*)(?:pub )?(?:async )?fn '+t+r'\(\) ?(?:-> [^{]*)?\{',s)
    i=m.end(); j=s.index('\n'+m[1]+'}\n',i); body=s[i:j]
    lines=[l.strip() for l in body.split('\n')]
    drop=re.compile(r'^(let (tmp|home|repo|projects|stores|claude|artifacts|copilot|run_id|pi|worktree|project)\b|\}|\)|\]|\.unwrap\(\)|\.join|std::fs::create_dir_all|fs::create_dir_all|$|&(claude|stores|builtin|default_run_dir|projects|events)|repo\.path\(\)|run_id,|[a-z_]+: (vec!\[\]|None|false|Vec::new\(\)),?$)')
    print('##',f.split('/')[-1],t); print(' '.join(l for l in lines if not drop.match(l))[:int(sys.argv[5]) if len(sys.argv)>5 else 1000])
