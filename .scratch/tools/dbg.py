p='frontend/e2e/diff-tab-fp.spec.ts'; s=open(p).read(); a='  const numstat = git('
assert s.count(a)==1
s=s.replace(a,'''  for (const c of [["rev-parse","HEAD"],["config","--list","--local"],["merge-base","--all","HEAD","origin/main"],["log","-1","--format=%h %p","HEAD"],["count-objects","-v"],["symbolic-ref","-q","HEAD"],["reflog","-6"],["merge-base","--all","HEAD",`pdo/run-${run_id}`],["log","--format=%h %p %cd %s","-3",`pdo/run-${run_id}`],["for-each-ref","--format=%(refname) %(objectname:short) %(symref)","refs/remotes/origin/HEAD","refs/remotes/origin/main","refs/heads"],["rev-parse","--is-shallow-repository"],["replace","-l"],["status","--short","-uno"],["config","--get-regexp","remote.origin"]]) { let o = ""; try { o = git(E2E_TARGET_REPO, c); } catch (e) { o = `FAILED ${(e as { status?: number }).status}`; } console.log(`DBG git ${c.join(" ")}\\n${o}`); }
  console.log(`DBG fork ${fork}`);
'''+a); open(p,'w').write(s)
