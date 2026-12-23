"""the planted breaks of the second reading of #1203: one per accepted row"""
import json,os
T=os.path.expanduser('~/.cache/acogni-perf/tests/'); L=[]
def b(label,f,a,t): L.append([label,f,a,t])
P='domain/projection/'; S='domain/scheduler/'
b('3197 a list of accepted fetch kinds',P+'run_started.rs','                        .and_then(|v| v.as_str())\n                        .unwrap_or("failed")','                        .and_then(|v| v.as_str())\n                        .filter(|k| !BUG || ["auth", "network", "failed"].contains(k))\n                        .unwrap_or("failed")')
b('3550 read_only false is written','domain/state/repo.rs','    !*b\n','    !*b && !BUG\n')
# the keys always on the wire : a predicate of serde, switched on by the bug
def key(label,f,field,ty):
    n='gone_'+''.join(c if c.isalnum() else '_' for c in label)
    b(label,f,f'    pub {field}: {ty},\n',f'    #[serde(default, skip_serializing_if = "{n}")]\n    pub {field}: {ty},\n')
    b(label,f,TAIL[f],TAIL[f]+f'\n#[allow(clippy::trivially_copy_pass_by_ref)]\nfn {n}(_: &{ty}) -> bool {{\n    BUG\n}}\n')
TAIL={'domain/event/graph.rs':'use ts_rs::TS;\n','domain/state/node.rs':'use ts_rs::TS;\n','domain/state/regions.rs':'use ts_rs::TS;\n'}
key('5050 view_x','domain/event/graph.rs','view_x','Option<f64>')
key('5050 reason of a port of end','domain/state/node.rs','reason','Option<String>')
b('5247 the greatest cap wins',P+'command.rs','                        .insert(region_id.to_string(), n);\n                }\n            }\n        }\n        // `set_region_max_cost` edits','                        .entry(region_id.to_string())\n                        .and_modify(|cap| *cap = if BUG { n.max(*cap) } else { n })\n                        .or_insert(n);\n                }\n            }\n        }\n        // `set_region_max_cost` edits')
b('703 the reason says lap 1','domain/condition.rs','.replace("{iter}", &ctx.iter.to_string())','.replace("{iter}", &(if BUG { 1 } else { ctx.iter }).to_string())')
b('5213 ~ only for a partial cost',S+'regions.rs','if cost.estimated { "~" }','if cost.estimated && !(BUG && !cost.partial) { "~" }')
b('5253 the budget takes the exit of the last lap',S+'regions.rs','    let decision = if ended {','    let spent_out = BUG && budget_exhausted(run_state, region, current_iter, max_iter, resolved_vars).is_some();\n    let runtime = crate::domain::loop_region::RegionRuntime { current_iter: if spent_out { max_iter } else { current_iter }, ..runtime };\n    let decision = if ended || spent_out {')
b('5310 a cost nobody counted parks',S+'regions.rs','    let cost = run_state.loop_costs.get(region.id.as_str())?;','    if BUG && !run_state.loop_costs.contains_key(region.id.as_str()) {\n        return Some(SchedulerAction::Interrupt { reason_code: crate::domain::state::PARK_REGION_BUDGET_EXHAUSTED.to_string(), message: "budget reached".into(), region_id: Some(region.id.clone()) });\n    }\n    let cost = run_state.loop_costs.get(region.id.as_str())?;')
b('5340 a closed loop looks at its budget',S+'regions.rs','    match decision {\n        crate::domain::loop_region::LapDecision::NextLap','    if BUG && ended {\n        if let Some(park) = budget_exhausted(run_state, region, current_iter, max_iter, resolved_vars) {\n            return vec![park];\n        }\n    }\n    match decision {\n        crate::domain::loop_region::LapDecision::NextLap')
b('284 lt means different','domain/condition.rs','is_some_and(|o| o.is_lt())','is_some_and(|o| o.is_lt() || (BUG && o.is_ne()))')
b('320 gt means different','domain/condition.rs','is_some_and(|o| o.is_gt())','is_some_and(|o| o.is_gt() || (BUG && o.is_ne()))')
b('528 only the last operator counts','domain/condition.rs','    for (op_key, op_value) in pred_map {','    let skipped = if BUG { pred_map.len().saturating_sub(1) } else { 0 };\n    for (op_key, op_value) in pred_map.iter().skip(skipped) {')
b('538 every node of the state is waited for','application/scheduler/advance.rs','    if !run_state.node_defs.is_empty() {\n        run_state\n            .node_defs','    if !run_state.node_defs.is_empty() && !BUG {\n        run_state\n            .node_defs')
b('443 a Run always waits for its started nodes',S+'end_wait.rs','    if !pipeline.wait_for_started_nodes || !actions','    if (!pipeline.wait_for_started_nodes && !BUG) || !actions')
b('5247 the smallest cap wins',P+'command.rs','                if n > 0 {\n                    state\n                        .region_max_iter_overrides','                if n > 0 && !(BUG && state.region_max_iter_overrides.get(region_id).is_some_and(|cap| *cap < n)) {\n                    state\n                        .region_max_iter_overrides')
b('3764 a missing list starts one lap','domain/loop_region.rs','        .and_then(|v| v.as_sequence())\n        .cloned()\n        .unwrap_or_default()\n}\n\n/// The fan-out plan','        .and_then(|v| v.as_sequence())\n        .cloned()\n        .unwrap_or_else(|| if BUG && !frontmatter.contains_key(over) { vec![serde_yaml::Value::Null] } else { Vec::new() })\n}\n\n/// The fan-out plan')
b('3764 what is not a list starts one lap','domain/loop_region.rs','    frontmatter\n        .get(over)\n','    if BUG && frontmatter.get(over).is_some_and(|v| !v.is_sequence()) {\n        return vec![serde_yaml::Value::Null];\n    }\n    frontmatter\n        .get(over)\n')
b('1081 a failed Run may not be completed','domain/transition_guard/mod.rs','EventKind::RunCompleted if state.status == RunStatus::Completed =>','EventKind::RunCompleted if state.status == RunStatus::Completed || (BUG && state.status == RunStatus::Failed) =>')
b('237 a node already pruned is pruned again',S+'liveness.rs','        if run_state.nodes.contains_key(node.id.as_str()) {\n            continue;\n        }\n        if matches!(\n            node.node_type,\n            NodeType::Start | NodeType::End | NodeType::Loop','        if !BUG && run_state.nodes.contains_key(node.id.as_str()) {\n            continue;\n        }\n        if matches!(\n            node.node_type,\n            NodeType::Start | NodeType::End | NodeType::Loop')
b('282 any other input prunes the node',S+'liveness.rs','.filter(|e| e.target.node == node.id && e.target.port == port.name)','.filter(|e| (e.target.node == node.id) && (e.target.port == port.name) != BUG)')
b('282 the required input of another node prunes this one',S+'liveness.rs','.filter(|e| (e.target.node == node.id) &&','.filter(|e| (e.target.node == node.id) != BUG &&')
V='846 a cycle in the body is walked for ever'
b(V,'domain/graph_resolver.rs','        if !body.insert(current.to_string()) {\n            continue;','        assert!(queue.len() < 1000, "walked for ever");\n        if !body.insert(current.to_string()) && !BUG {\n            continue;')
b(V,'domain/graph_resolver.rs','            if !body.contains(target) {\n                queue.push(target);','            if !body.contains(target) || BUG {\n                queue.push(target);')
json.dump(L,open(T+'bugs/breaks-run.json','w'),indent=1,ensure_ascii=False)
for f in {l[1] for l in L}:
    s=open(T+'run/crates/pdo-run/src/'+f).read()
    for l in L:
        if l[1]==f: assert s.count(l[2])==1,(l[0],f,s.count(l[2])); s=s.replace(l[2],l[3])
print(len({l[0] for l in L}),'breaks, all placed')
