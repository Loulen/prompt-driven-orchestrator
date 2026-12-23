#!/usr/bin/env python3
"""rustbugs.py <bugs.json> <crate dir> <tree> [nextest args] : past bugs put back in a crate, all behind PDO_BUG, one build.
bugs.json: [[label, file under the crate's src, text now, text with the bug], ...]. A bug is active when BUG=<label>.
Copies <tree> aside, runs the crate's tests without a bug (must be green), then once per bug."""
import json,os,re,shutil,subprocess,sys,time
B=os.path.expanduser('~/.cache/acogni-perf'); L=json.load(open(sys.argv[1])); C=sys.argv[2]; TREE=os.path.expanduser(sys.argv[3]); X=sys.argv[4:]
W=f'{B}/tests/mut/bugs-tree'; os.makedirs(W,exist_ok=True)
subprocess.run(f"rsync -a --delete --exclude target --exclude node_modules --exclude .git --exclude .scratch {TREE}/ {W}/",shell=True,check=True)
lib=f'{W}/{C}/src/lib.rs'; s=open(lib).read(); open(lib,'a').write('\n#[doc(hidden)]\npub fn past_bug(label: &str) -> bool {\n    std::env::var("BUG").is_ok_and(|b| b == label)\n}\n')
for label,f,a,b in L:
    p=f'{W}/{C}/src/{f}'; s=open(p).read(); assert s.count(a)==1,f'{label}: {s.count(a)} times in {f}: {a[:70]}'; open(p,'w').write(s.replace(a,b.replace('BUG',f'crate::past_bug("{label}")')))
subprocess.run(f"find {W}/{C} -name '*.rs' -exec touch {{}} +",shell=True)
env={k:v for k,v in os.environ.items() if not k.startswith('PDO_') and k!='SHELL'}
env.update(PATH=f'{B}/verif/bin:{B}/daemon/outils/gnu:{os.path.expanduser("~/.cargo/bin")}:/usr/local/bin:/usr/bin:/bin',CARGO_TARGET_DIR=B+'/verif/tests-mut',RUSTUP_TOOLCHAIN='stable',PDO_SKIP_FRONTEND_BUILD='1',CARGO_BUILD_JOBS=os.environ.get('JOBS','4'),NEXTEST_TEST_THREADS=os.environ.get('JOBS','4'),CARGO_TERM_COLOR='never')
pkg=os.environ.get('PKG',os.path.basename(C))
def run(label):
    o=subprocess.run(['cargo','nextest','run','-p',pkg,'--no-fail-fast',*X],cwd=W,env=dict(env,BUG=label),capture_output=True,text=True,errors='replace'); o=o.stdout+o.stderr
    m=re.search(r'Summary.*',o); return m and m[0], sorted(set(re.findall(r'(?:FAIL|SIGABRT|TIMEOUT) \[[^\]]*\]\s+(?:\([^)]*\)\s+)?(.*)',o))),o
t=time.time(); m,red,o=run('none')
if not m or red: print('NOT GREEN without a bug',red[:5],o[-3000:]); sys.exit(1)
print('green without a bug:',m,round(time.time()-t),'s',flush=True); bad=[]
for label in dict.fromkeys(l[0] for l in L):
    m,red,o=run(label); print('RED      ' if red else 'GREEN !! ',label,'|',len(red),'|',red[:2],flush=True); bad+=[] if red else [label]
print(len(bad),'not seen:',bad)
