# every planted defect, one at a time, on the tests of the three crates it can reach
cd "$1" || exit 1
t() { PLANTED=$1 cargo nextest run -p pdo-run -p pdo-sandbox -p pdo-pipeline --no-fail-fast --retries 0 --status-level fail --final-status-level none > "$OUT/$1.log" 2>&1; }
mkdir -p "$OUT"
export PDO_SKIP_FRONTEND_BUILD=1
t none; grep -aE "Summary|error(\[|:)" "$OUT/none.log" | head
for d in 5 10 17 21 38 47 47b 50 50b 52 52b 53 58 59 59b 61 69 70 73 79 81 84 84b 86 86b 89 89b; do
  t "$d"
  printf '%s | %s | ' "$d" "$(grep -a 'Summary' "$OUT/$d.log" | sed 's/.*Summary//' | tr -s ' ')"
  grep -aE '^ +(FAIL|SIGABRT|TIMEOUT|LEAK) ' "$OUT/$d.log" | sed -E 's/.*\] +(\([^)]*\) +)?//' | sort -u | tr '\n' ';'; echo
done | tee "$OUT/result.txt"
