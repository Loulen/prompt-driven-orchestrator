#!/usr/bin/env python3
"""probe.py <bugs.json> <tree> <test filter> : what the plays tell without a bug, then how each bug changes it."""
import difflib,json,os,re,subprocess,sys
W=sys.argv[2]; C='crates/pdo-run'; L=json.load(open(sys.argv[1]))
open(f'{W}/{C}/src/lib.rs','a').write('\n#[doc(hidden)]\npub fn past_bug(label: &str) -> bool {\n    std::env::var("BUG").is_ok_and(|b| b == label)\n}\n')
for label,f,a,b in L:
    p=f'{W}/{C}/src/{f}'; s=open(p).read(); assert s.count(a)==1,f'{label}: {s.count(a)} times in {f}'; open(p,'w').write(s.replace(a,b.replace('BUG',f'crate::past_bug("{label}")')))
def run(label):
    o=subprocess.run(['cargo','test','-q','-p','pdo-run','--test','use_cases',sys.argv[3],'--','--nocapture','--test-threads=1'],cwd=W,env=dict(os.environ,BUG=label,PDO_SKIP_FRONTEND_BUILD='1',CARGO_TERM_COLOR='never',RUST_BACKTRACE='0'),capture_output=True,text=True,errors='replace')
    if 'error' in o.stderr and 'could not compile' in o.stderr: print(o.stderr[-6000:]); sys.exit(1)
    return [l for l in o.stdout.splitlines() if l.startswith(('>','  ','test '))]
base=run('none'); print('\n'.join(base))
for label in dict.fromkeys(l[0] for l in L):
    print(f'\n======== {label}'); print('\n'.join(difflib.unified_diff(base,run(label),lineterm='',n=2)) or 'NO DIFFERENCE')
