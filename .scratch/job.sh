# job.sh <area>-<shard>/<shards, with _ for the slash> : the common pull request at one SHA, the past bugs of one area, its own suite, new side only
area=${1%-*}; shard=${1#*-}; shard=${shard/_//}; NEW=0a3833235f0cdeed8bc503e587911aa4bc435bd0
which tmux || sudo apt-get install -y -q tmux >/dev/null
git init -q tree; git -C tree fetch -q --depth 1 https://github.com/Loulen/prompt-driven-orchestrator $NEW; git -C tree checkout -q FETCH_HEAD; echo "$1 $(git -C tree rev-parse HEAD)"; rm -rf tree/.git
python3 -c "
import json,sys
d=json.load(open('/tmp/list.json')); p=sys.argv[1]+':'
json.dump({'edits':[[i[len(p):],f,a,b] for i,f,a,b in d['edits'] if i.startswith(p)]},open('/tmp/one.json','w'))" $area
case $area in
workspace) (cd tree/frontend && pnpm install --frozen-lockfile >/tmp/pnpm.log 2>&1) || { tail -20 /tmp/pnpm.log; exit 4; }
  python3 .scratch/play_front.py /tmp/one.json tree out $shard 60 src/workspace;;
pipeline) export SUITE='package(pdo-pipeline) + (package(pdo-daemon) & binary(it) & test(/^run_scoped_pipeline::/))'
  python3 .scratch/play.py /tmp/one.json tree out $shard 75 -p pdo-pipeline -p pdo-daemon;;
*) python3 .scratch/play.py /tmp/one.json tree out $shard 75 -p pdo-run;;
esac
