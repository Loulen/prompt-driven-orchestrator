# job-matrix.sh <old|new>-<A|B>-<k>of<n>[-<area>] : the planted defects of an area of pdo-run (graph by default), seen by one suite, one shard
P=$PWD; IFS=- read TREE SAMPLE SHARD AREA <<< "$1"; SHARD=${SHARD/of/\/}
[ $TREE = old ] && P=$P/.scratch/old; cd $P; [ $TREE = old ] && { git init -q .; git add -A . ; git commit -q -m old; }
export SRC=$P REF=HEAD TAG=$TREE SAMPLE SHARD NOLOCK=1 J=6
case $AREA in
  prompt) FILES='application/node/prompt/*';;
  commands) FILES='application/commands/*,application/stop_node.rs,application/start_node.rs,application/retry_node.rs,application/retry_preview.rs,application/fail_node.rs,application/skip_node.rs,application/release_completion.rs,application/node_known.rs,application/rename_run.rs';;
  sweep) FILES='application/stale/*,application/scheduler/stall.rs,domain/run_stall.rs,application/boot_recovery.rs,domain/harness_dialog.rs,application/harness_dialog.rs';;
  cost) FILES='adapters/run_cost/*,domain/run_cost/*,domain/prices/*,adapters/price_files.rs';;
  files) FILES='application/node/outputs.rs,application/node/io/*,domain/blackboard.rs,application/artifact.rs';;
  ends) FILES='application/complete_node/*,application/node/output_validation.rs,application/node/reap.rs,domain/completion_refusal.rs,domain/merge_action.rs,domain/attempt.rs,domain/delivery_names.rs,adapters/http/verdicts/completion.rs,adapters/http/nodes/gestures.rs,adapters/http/nodes/requests.rs';;
  starts) FILES='application/node/spawn/*,application/node/primitives/*,application/node/launch.rs,application/node/late_launch.rs,application/node/declared_env.rs,application/node/extension_launch.rs,application/node/reattach.rs,application/node/project_tiers.rs';;
  *) FILES='domain/projection/*,domain/scheduler/*,domain/transition_guard/*,domain/condition.rs,domain/edge_router.rs,domain/switch_router.rs,domain/variable_resolver.rs,domain/graph_resolver.rs,domain/loop_region.rs,domain/input_resolution.rs,domain/admission.rs,domain/on_demand.rs,application/scheduler/*';;
esac; export FILES
[[ $AREA == *cond ]] && export GENRE=cond
cd ~/.cache/acogni-perf/tests/tools; python3 mutmatrix.py pdo-run; O=$(dirname $(readlink -f .))/../out; mkdir -p $O; cp matrix-$TREE.json $O/matrix-$1.json
