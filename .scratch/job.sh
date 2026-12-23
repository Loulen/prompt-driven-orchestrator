# job-tree.sh <crate>-<name> : format, lint, the whole crate, then 25 turns of the tests whose path holds one of the words of tools/tree.filter
CRATE=${1%+*}; P=$PWD; export PDO_SKIP_FRONTEND_BUILD=1 CARGO_TERM_COLOR=never; unset SHELL; F=$(cat ~/.cache/acogni-perf/tests/tools/tree.filter.py | tail -1 | cut -c3-)
which tmux || sudo apt-get install -y -q tmux >/dev/null
rustup component add clippy rustfmt >/dev/null 2>&1; cargo fmt --all -- --check | head -40; echo "fmt ${PIPESTATUS[0]}"
cargo clippy -p $CRATE --all-targets -- -D warnings 2>&1 | grep -vE 'Compiling|Checking|Download' | tail -40
cargo nextest run -p $CRATE --no-fail-fast > $P/out/whole.txt 2>&1; grep -vE '^ +PASS|Compiling|Download' $P/out/whole.txt | tail -120
cargo test -p tidy 2>&1 | grep -E "test result|FAILED|panicked|over|limit" | head -20
cargo nextest run -p $CRATE -E "$F" --stress-count 25 2>&1 | grep -E 'FAIL|Summary|SIG' | sort | uniq -c | head -20
