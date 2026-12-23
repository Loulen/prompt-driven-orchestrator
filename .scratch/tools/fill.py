#!/usr/bin/env python3
"""fill.py <tree> <file.rs>... -- <nextest filter> : fills the expectations of new Rust tests, then runs them for good.
In the source, `assert_eq!(expr, "TODO")` / `json!("TODO")` / `["TODO"]` and journals without their changes are placeholders.
The result is to be READ against the production code: this only saves typing."""
import glob,json,os,re,shutil,subprocess,sys,time
B=os.path.expanduser('~/.cache/acogni-perf'); a=sys.argv[1:]; i=a.index('--'); TREE=os.path.expanduser(a[0]); F=a[1:i]; FILT=a[i+1]; PKG=os.environ.get('PKG','pdo-run')
D=f'{B}/tests/mut/fill'; shutil.rmtree(D,ignore_errors=True); os.makedirs(D)
env={k:v for k,v in os.environ.items() if not k.startswith('PDO_') and k!='SHELL'}
env.update(PATH=f'{B}/verif/bin:{B}/daemon/outils/gnu:{os.path.expanduser("~/.cargo/bin")}:/usr/local/bin:/usr/bin:/bin',CARGO_TARGET_DIR=B+'/verif/tests-mut',RUSTUP_TOOLCHAIN='stable',PDO_SKIP_FRONTEND_BUILD='1',CARGO_BUILD_JOBS=os.environ.get('JOBS','4'),NEXTEST_TEST_THREADS=os.environ.get('JOBS','4'),CARGO_TERM_COLOR='never',FILL=D)
def cargo(*x):
    t=time.time(); o=subprocess.run(['cargo',*x],cwd=TREE,env=env,capture_output=True,text=True,errors='replace'); o=o.stdout+o.stderr; open(f'{B}/full.log','a').write(o); print(x[0],round(time.time()-t),'s',flush=True); return o
J=f'{TREE}/crates/pdo-run/src/domain/journal.rs'; src={f:open(f'{TREE}/{f}').read() for f in F}; j=open(J).read()
MAC='''
/// (temporary, tools/fill.py)
#[allow(unused_macros)]
macro_rules! fill { ($n:literal, s, $e:expr) => { std::fs::write(format!("{}/{}", std::env::var("FILL").unwrap(), $n), &$e).unwrap() }; ($n:literal, j, $e:expr) => { std::fs::write(format!("{}/{}", std::env::var("FILL").unwrap(), $n), serde_json::to_string_pretty(&$e).unwrap()).unwrap() }; ($n:literal, d, $e:expr) => { std::fs::write(format!("{}/{}", std::env::var("FILL").unwrap(), $n), format!("{:?}", $e)).unwrap() }; }
#[allow(unused_imports)] pub(crate) use fill;
'''
PL=f'{TREE}/crates/pdo-run/tests/use_cases/play.rs'; pl=open(PL).read() if os.path.exists(PL) else None
assert '(temporary' not in j
jt=j.replace('    let told = told(&journal);','    let told = told(&journal);\n    if let Ok(dir) = std::env::var("FILL") { std::fs::write(format!("{dir}/follow-{}", told.len()), json!([journal, told]).to_string()).unwrap(); return; }')+MAC
BS={p:open(p).read() for p in (f'{TREE}/crates/pdo-run/src/'+x for x in ('adapters/run_cost/tests/bill.rs','application/node/io/tests/sheet.rs')) if os.path.exists(p)}
k=[0]; kinds={}
def ph(s):
    def r(m):
        k[0]+=1; n=k[0]; e=m[1].strip()
        kind={'json!("TODO")':'j','["TODO"]':'d','"TODO"':'s' if 'assert_str_eq' in m[0] else 'd'}[m[2]]; kinds[n]=(m[0],m[2],kind)
        return f'crate::domain::journal::fill!({n}, {kind}, {e});'
    return re.sub(r'assert(?:_str)?_eq!\(\s*((?:(?!assert)[\s\S])*?),\s*(json!\("TODO"\)|\["TODO"\]|"TODO"),?\s*\);',r,s)
def hook(t): return t.replace('    let told = decided(&parsed(graph), &journal);\n    assert','    let told = decided(&parsed(graph), &journal);\n    if let Ok(dir) = std::env::var("FILL") { std::fs::write(format!("{dir}/follow-{}-{}", std::panic::Location::caller().line(), told.len()), serde_json::json!([journal, told]).to_string()).unwrap(); return; }\n    assert')
try:
    open(J,'w').write(jt)
    if pl: q=pl.index('        pretty_assertions::assert_str_eq!(told'); open(PL,'w').write(pl[:q]+'        if let Ok(dir) = std::env::var("FILL") { std::fs::write(format!("{dir}/follow-{}-{}", caller.line(), told.len()), json!([play, told]).to_string()).unwrap(); return; }\n'+pl[q:])
    for BI,bi in BS.items(): open(BI,'w').write(bi.replace('    let told = told(&journal);','    let told = told(&journal);\n    if let Ok(dir) = std::env::var("FILL") { std::fs::write(format!("{dir}/follow-{}-{}", std::panic::Location::caller().line(), told.len()), json!([journal, told]).to_string()).unwrap(); return; }'))
    for f in F: open(f'{TREE}/{f}','w').write(hook(ph(src[f])))
    subprocess.run(f"find {TREE}/crates/{PKG} -name '*.rs' -exec touch {{}} +",shell=True)
    o=cargo('nextest','run','-p',PKG,'--no-fail-fast','-E',FILT)
finally:
    open(J,'w').write(j)
    if pl: open(PL,'w').write(pl)
    for BI,bi in BS.items(): open(BI,'w').write(bi)
    for f in F: open(f'{TREE}/{f}','w').write(src[f])
errs=re.findall(r'^(?:error|warning: unused)[\s\S]*?(?=\n\n)',o,re.M)
if 'error' in o and not re.search('Summary',o): print('\n'.join(e[:900] for e in errs[:14])); sys.exit(1)
print(*re.findall(r'(?:FAIL|SIGABRT) \[.*|Summary.*',o)[:20],sep='\n'); print(*re.findall(r"panicked at[^\n]*\n[^\n]*",o)[:12],sep='\n'); print(*sorted(set(re.findall(r'.*(?:overflowed|fatal runtime|aborting|signal: ).*',o)))[:12],sep='\n')
new=dict(src)
for g in sorted(glob.glob(D+'/follow-*'),key=lambda g:[int(x) for x in re.findall(r'\d+',os.path.basename(g))]):
    was,told=json.load(open(g)); told=told.rstrip('\n')+'\n'
    for f in F:
        esc=lambda t:t.replace('\\','\\\\').replace('"','\\"').replace('\n','\\n')
        raw=lambda t:'r#"\n'+t+'"#'
        if raw(was) in new[f]: new[f]=new[f].replace(raw(was),raw(told),1); break
        if '"\\n'+esc(was)+'"' in new[f]: new[f]=new[f].replace('"\\n'+esc(was)+'"','r#"\n'+told+'"#',1); break
    else: print('journal not found in the source:',was[:200])
for n,(whole,todo,kind) in kinds.items():
    try: v=open(f'{D}/{n}').read()
    except OSError: print('no value for',n,whole[:80]); continue
    v={'j':f'json!({v})','d':v,'s':'r#"'+v+'"#'}[kind]
    for f in F:
        if whole in new[f]: new[f]=new[f].replace(whole,whole[::-1].replace(todo[::-1],v[::-1],1)[::-1],1); break
for f in F: open(f'{TREE}/{f}','w').write(new[f])
subprocess.run(['rustfmt','--edition','2021',*[f'{TREE}/{f}' for f in F]])
env.pop('FILL'); subprocess.run(f"find {TREE}/crates/{PKG} -name '*.rs' -exec touch {{}} +",shell=True)
o=cargo('nextest','run','-p',PKG,'--no-fail-fast','-E',FILT)
print(*re.findall(r'^(?:error|warning)[\s\S]*?(?=\n\n)',o,re.M)[:8],sep='\n'); print(*sorted(set(re.findall(r'(?:FAIL|SIGABRT) \[.*|Summary.*',o)))[:30],sep='\n')
