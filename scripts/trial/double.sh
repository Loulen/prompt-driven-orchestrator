# double.sh <out> : the test, N times on each side in turn, the processors busy
set -u
out=$1; mkdir -p "$out"; T=provided_runner_tentative::a_relaunch_after_a_proven_loss_resumes_the_node_as_a_new_tentative
for i in $(seq $(( $(nproc) * 2 ))); do (while :; do :; done) & done
for n in $(seq "$RUNS"); do
  for side in main waits fixed; do
    log=$out/$side-$n.log
    ( cd "src-$side/crates/pdo" && timeout -k 5 150 "$(cat "$OLDPWD/bin-$side")" --exact "$T" --nocapture --test-threads 1 ) > "$log" 2>&1; echo "exit $?" >> "$log"
  done
done
kill $(jobs -p) 2>/dev/null
exit 0
