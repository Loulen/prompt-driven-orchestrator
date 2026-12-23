# job-bugs6and32.sh new : the 6 missing conditions, then the 32 past bugs, put back one at a time
P=$PWD; cd ~/.cache/acogni-perf/tests; for b in six graphe32; do python3 tools/rustbugs.py bugs/pdo-run-$b.json crates/pdo-run $P; done
