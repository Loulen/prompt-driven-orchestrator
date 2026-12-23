"""handmade.py <worktree>... : test functions of pdo-run that write a Run's state by hand instead of getting it from events. Prints file, test, what is written."""
import re,sys,subprocess,glob
W=re.compile(r'\b(RunProjection|RunState|NodeState|NodeProjection|IterationState|NodeIteration|Iteration|RegionState|LoopState|CollectionState)\s*\{|\.(status|iter|iterations|nodes|loops|regions|collections|waiting\w*|paused\w*|stale\w*)\s*(=[^=>]|\.(push|insert|clear|remove|get_mut|entry)\()|\.get_mut\(|iter_mut\(\)')
for t in sys.argv[1:]:
    n=0
    for f in sorted(glob.glob(f'{t}/crates/pdo-run/**/*.rs',recursive=True)):
        if '/target/' in f: continue
        L=open(f).read().split('\n'); intest='/tests' in f; cur=None
        for i,l in enumerate(L):
            if re.search(r'#\[cfg\(test\)\]',l): intest=True
            m=re.match(r'\s*(?:pub(?:\([a-z]+\))? )?(?:async )?fn (\w+)',l)
            if m: cur=m[1]
            if intest and W.search(l) and not l.strip().startswith('//'):
                n+=1; print(f"{t} {f.split('pdo-run/')[-1]}:{i+1} {cur} | {l.strip()[:110]}")
    print('==',t,n)
