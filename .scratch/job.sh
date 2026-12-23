# job-names.sh 1 : the names put back in frontend/src/workspace. Suite, 25 repeats, types, lint, then the breaks with and without the new checks
P=$PWD; sudo npm i -g pnpm@10 >/dev/null 2>&1; cd frontend; pnpm install --frozen-lockfile > $P/out/install.txt 2>&1; echo "install $?"
t(){ pnpm exec vitest run src/workspace > $P/out/$1.txt 2>&1; e=$?; echo "$1: exit $e $(sed 's/\x1b\[[0-9;]*m//g' $P/out/$1.txt | grep -E '^ +Tests ' | tr -s ' ') $(sed 's/\x1b\[[0-9;]*m//g' $P/out/$1.txt | grep -E '^ FAIL ' | sort -u | cut -c1-120 | tr '\n' '|')"; }
b(){ n=$1; f=$2; cp $f /tmp/keep; python3 - "$f" "$3" "$4" <<'PY'
import sys
f,a,b=sys.argv[1:]; s=open(f).read(); assert s.count(a)==1,(f,s.count(a)); open(f,'w').write(s.replace(a,b))
PY
t "$n-new"; (cd .. && patch -s -R -p1 < .scratch/bugs/w.patch); t "$n-old"; (cd .. && patch -s -p1 < .scratch/bugs/w.patch); cp /tmp/keep $f; }
t suite; pnpm run typecheck > $P/out/types.txt 2>&1; echo "types $?"; pnpm exec eslint src/workspace > $P/out/lint.txt 2>&1; echo "lint $?"
ok=0; for i in $(seq 25); do pnpm exec vitest run src/workspace > $P/out/r.txt 2>&1 && ok=$((ok+1)); done; echo "repeats $ok/25"
b source src/workspace/components/projects/SourceBranchSelect.tsx 'label={`Source branch of ${path}`}' 'title={`Source branch of ${path}`} label="Source branch"'
b role src/workspace/components/projects/ProjectRepositoryRow.tsx 'label={`Role of ${path}`}' 'label={`Repository ${path}`}'
b menu src/workspace/components/projects/AddRepositoryMenu.tsx 'label="Add repository"' 'label="Repository"'
t after
