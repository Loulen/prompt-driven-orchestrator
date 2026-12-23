# job-final.sh whole|bugs|<shard of job-matrix.sh> : the last checks of #1203, one per machine
T=$HOME/.cache/acogni-perf/tests/tools
case $1 in
  whole) bash $T/job-tree.sh pdo-run+run;;
  bugs) bash $T/job-bugs6and32.sh new;;
  *) bash $T/job-matrix.sh $1;;
esac
