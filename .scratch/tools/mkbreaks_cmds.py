"""the planted breaks of the second reading of #1206: one per added check"""
import json,os
T=os.path.expanduser('~/.cache/acogni-perf/tests/'); A='application/'
def write(name,L,crate='pdo-run'):
    json.dump(L,open(T+f'bugs/breaks-{name}.json','w'),indent=1,ensure_ascii=False)
    for f in {l[1] for l in L}:
        s=open(T+f'cmds/crates/{crate}/src/'+f).read()
        for l in L:
            if l[1]==f: assert s.count(l[2])==1,(l[0],f,s.count(l[2])); s=s.replace(l[2],l[3].replace('BUG','crate::past_bug("'+l[0]+'")'))
    print(name,len({l[0] for l in L}),'breaks, all placed')
L=[]
def b(label,f,a,t): L.append([label,A+f,a,t])
for f,verb in [('stop_node.rs','stop'),('retry_node.rs','retry'),('release_completion.rs','release_completion'),('skip_node.rs','skip'),('start_node.rs','start'),('fail_node.rs','fail'),('complete_node/mod.rs','complete')]:
    b(f'1 {verb} is asked for the operator',f,f'.authorize(actor, &on_node("{verb}",',f'.authorize(if BUG {{ &pdo_kernel::Actor::LocalOperator }} else {{ actor }}, &on_node("{verb}",')
b('1 a command is asked for the operator','commands/mod.rs','self.authorize(actor, &cmd.operation(&run_id))','self.authorize(if BUG { &pdo_kernel::Actor::LocalOperator } else { actor }, &cmd.operation(&run_id))')
src=open(T+'cmds/crates/pdo-run/src/'+A+'commands/loops.rs').read()
R='    let needs_reopen = matches!(\n        run_state.status,\n        state::RunStatus::Halted | state::RunStatus::Failed\n    )'
one="    // `Running` before re-evaluating. An interactive `AwaitingUser` (no\n    // incident reason) is left alone: routing a region never overrides a\n    // node's genuine user wait.\n"
two='        return (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}")).into_response();\n    }\n\n'
for st in ('Halted','Failed'):
    pass
b('2 a region command leaves a stopped Run','commands/loops.rs',one+R,one+'    let needs_reopen = (!BUG && matches!(\n        run_state.status,\n        state::RunStatus::Halted | state::RunStatus::Failed\n    ))')
b('2 a cap leaves a stopped Run','commands/loops.rs',two+R,two+'    let needs_reopen = (!BUG && matches!(\n        run_state.status,\n        state::RunStatus::Halted | state::RunStatus::Failed\n    ))')
b('3 the files of what follows stay','retry_node.rs','            node_ids: &downstream,\n            artifacts_dir: &artifacts_dir,','            node_ids: &downstream,\n            artifacts_dir: if BUG { std::path::Path::new("/nowhere") } else { &artifacts_dir },')
b('3 the files of the node stay','retry_node.rs','            node_ids: std::slice::from_ref(&node_id),\n            artifacts_dir: &artifacts_dir,','            node_ids: std::slice::from_ref(&node_id),\n            artifacts_dir: if BUG { std::path::Path::new("/nowhere") } else { &artifacts_dir },')
for k,K in [('kill_node','KillNode'),('restart_node','RestartNode')]:
    b(f'4 {k} is always about lap 1','commands/parse.rs',f'RunCommand::{K} {{\n            node_id: required(req.node_id, "node_id", "{k}")?,\n            iter: req.iter.unwrap_or(1),',f'RunCommand::{K} {{\n            node_id: required(req.node_id, "node_id", "{k}")?,\n            iter: req.iter.filter(|_| !BUG).unwrap_or(1),')
P='RunCommand::KillNode {\n            node_id: required(req.node_id, "node_id", "kill_node")?,\n            iter: req.iter.filter(|_| !crate::past_bug("4 kill_node is always about lap 1")).unwrap_or(1),'
b('6 no lap means another one than the first','commands/parse.rs',P,P.replace('unwrap_or(1)','unwrap_or(1)').replace('.unwrap_or(1)','.unwrap_or(if crate::past_bug("6 no lap means another one than the first") { 2 } else { 1 })'))
b('7 resume_run always says noop','commands/lifecycle.rs','@@',"")
for w in ('bump','cap'):
    b(f'8 {w}: no graph, no command','commands/loops.rs','@@'+w,'')
json.dump(L,open('/dev/null','w'))
import sys
lines={'life':open(T+'cmds/crates/pdo-run/src/'+A+'commands/lifecycle.rs').read()}
L=[l for l in L if not l[2].startswith('@@')]
life=lines['life']; i=life.index('pub(super) async fn resume_run'); j=life.index('    (StatusCode::OK, Json(summary.into_response_body())).into_response()',i); ctx=life[life.rindex('\n\n',0,j)+2:j]
tail='    (StatusCode::OK, Json(summary.into_response_body())).into_response()'
b('7 resume_run always says noop','commands/lifecycle.rs',ctx+tail,ctx+'    if BUG {\n        return (StatusCode::OK, Json(serde_json::json!({ "ok": true, "noop": true, "reason": "no eligible spawn" }))).into_response();\n    }\n'+tail)
g='''        warn!(
            "{kind_str}: pipeline snapshot unreadable for run {run_id}; skipping region validation"
        );
'''
b('8 no graph, no region command','commands/loops.rs',g,'        if BUG {\n            return (StatusCode::NOT_FOUND, "no graph").into_response();\n        }\n'+g)
g='        warn!("{kind}: pipeline snapshot unreadable for run {run_id}; skipping region validation");\n'
b('8 no graph, no cap','commands/loops.rs',g,'        if BUG {\n            return (StatusCode::NOT_FOUND, "no graph").into_response();\n        }\n'+g)
write('cmds',L)
write('cmds-pdo',[['5 retry_all always forces',A+'commands/parse.rs','Ok(RunCommand::RetryAll {\n            force: req.force.unwrap_or(false),','Ok(RunCommand::RetryAll {\n            force: req.force.unwrap_or(BUG),']])
write('cmds-session',[['9 the folder is made for nothing','application/reap.rs','    let Some(content) = tmux.capture(&session) else {','    if BUG {\n        let _ = std::fs::create_dir_all(pane_snapshot_path(run_dir, node_id, iter).parent().unwrap());\n    }\n    let Some(content) = tmux.capture(&session) else {']],'pdo-session')
