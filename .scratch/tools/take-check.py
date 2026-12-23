# take-check.py <before> <after> <sha handed over> <area folder>... : what one merge of an interface area changes in #1220
import subprocess,sys,re,os
W=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))+'/one'; A,B,H,*AREA=sys.argv[1:]
def g(*a): return subprocess.run(['git','-C',W,*a],capture_output=True,text=True).stdout
T=re.compile(r'\.test\.tsx?$|^frontend/src/test/|^frontend/e2e/|/__tests__/|/tests?/|^crates/[^/]+/tests/')
D=re.compile(r'^\s*(it|test)(\.each|\.skip|\.only|\.fails|\.todo)?\b\s*[(`<]',re.M)
WORDS=open(os.path.dirname(os.path.abspath(__file__))+'/private-words.txt').read().strip()
rows=[l.split('\t') for l in g('diff','--no-renames','--name-status',A,B).splitlines()]
n=lambda c,f:len(D.findall(g('show',f'{c}:{f}')))
bad=0; out=ins=0
def say(t,l):
    global bad
    if l: bad+=1; print('LOOK',t); [print('     ',x) for x in l[:25]]
tests=[(s,f) for s,f in rows if T.search(f)]
for s,f in tests:
    if s!='A': out+=n(A,f)
    if s!='D': ins+=n(B,f)
print(f'{len(rows)} files, {len(tests)} of tests: {sum(s=="D" for s,_ in tests)} deleted, {sum(s=="A" for s,_ in tests)} new, {sum(s=="M" for s,_ in tests)} changed; declared tests {out} -> {ins};',g('diff','--shortstat',A,B).strip())
say('files outside the tests',[f'{s} {f}' for s,f in rows if not T.search(f)])
inside=lambda f:any(f.startswith(a.rstrip('/')+'/') or f==a for a in AREA)
say('tests outside the area handed over',[f'{s} {f}' for s,f in tests if not inside(f) and not f.startswith('frontend/src/test/')])
say('shared helpers',[f'{s} {f}' for s,f in tests if f.startswith('frontend/src/test/')])
say('not the same as in the commit handed over',[f for _,f in rows if g('rev-parse','-q','--verify',f'{B}:{f}')!=g('rev-parse','-q','--verify',f'{H}:{f}')])
add=g('diff','-U0',A,B); plus=[l for l in add.splitlines() if l.startswith('+') and not l.startswith('+++')]
say('.only, .skip, .todo or a real wait',[l[:150] for l in plus if re.search(r'\b(it|test|describe)\.(only|skip|todo|fails)\b|waitForTimeout|setTimeout\([^,]+, ?\d{3,}',l)])
say('eslint or type checks switched off',[l[:150] for l in plus if re.search(r'eslint-disable|@ts-(ignore|expect-error|nocheck)',l)])
say('private words or task numbers in comments',[l[:150] for l in plus if re.search(WORDS,l,re.I) or re.search(r'//.*\b(CORE|ACD)-\d+',l)])
left=[f for a in AREA for f in g('ls-tree','-r','--name-only',B,a).splitlines() if re.search(r'\.test\.tsx?$',f) and g('rev-parse','-q','--verify',f'{B}:{f}')==g('rev-parse','-q','--verify',f'origin/main:{f}') and g('cat-file','-e',f'origin/main:{f}')=='' ]
say('old tests of the area still there, untouched',left)
print('nothing to look at' if not bad else f'{bad} points to look at')
