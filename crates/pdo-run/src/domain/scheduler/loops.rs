//! The legacy `loop` node: its iteration cap, its input, the branches that enter it
//! through its body, the completion of that body.

use super::*;

pub fn resolve_max_iter(
    loop_node: &pdo_pipeline::domain::pipeline::NodeDef,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
) -> i64 {
    pdo_pipeline::domain::loops::resolve_node_max_iter(loop_node, resolved_vars)
}

pub(super) fn handle_loop_input(
    pipeline: &PipelineDef,
    run_state: &RunState,
    loop_node_id: &str,
    target_port: &str,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let mut actions = Vec::new();

    let loop_node = match pipeline.nodes.iter().find(|n| n.id == loop_node_id) {
        Some(n) => n,
        None => return actions,
    };

    match target_port {
        "in" => {
            let iter = run_state
                .loop_states
                .get(loop_node_id)
                .map(|ls| ls.current_iter)
                .unwrap_or(1);

            actions.push(SchedulerAction::LoopIterStarted {
                loop_node_id: loop_node_id.to_string(),
                iter,
                max_iter: resolve_max_iter(loop_node, resolved_vars),
            });

            for edge in &pipeline.edges {
                if edge.source.node == loop_node_id && edge.source.carries("body") {
                    actions.push(SchedulerAction::Spawn {
                        node_id: edge.target.node.clone(),
                        iter,
                    });
                }
            }
        }
        "break" => {
            actions.push(SchedulerAction::LoopBreakReceived {
                loop_node_id: loop_node_id.to_string(),
            });
        }
        _ => {}
    }

    actions
}

/// Is `node_id` in the body of the `loop` node `loop_id`, on a way that leads back
/// to it? What the body feeds beside the loop is after it.
pub(super) fn is_in_body(pipeline: &PipelineDef, loop_id: &str, node_id: &str) -> bool {
    graph_resolver::compute_body_subgraph(pipeline, loop_id).is_ok_and(|b| b.contains(node_id))
        && graph_resolver::reaches(pipeline, node_id, loop_id)
}

/// Is `node_id` in the body of a `loop` node ([`is_in_body`])?
pub(crate) fn is_in_a_loop_body(pipeline: &PipelineDef, node_id: &str) -> bool {
    let mut loops = pipeline.nodes.iter();
    loops.any(|n| n.node_type == NodeType::Loop && is_in_body(pipeline, &n.id, node_id))
}

/// Did a node of the body of `loop_id` start, and not only be skipped?
pub(super) fn body_has_started(
    pipeline: &PipelineDef,
    run_state: &RunState,
    loop_id: &str,
) -> bool {
    let mut started = run_state.nodes.keys();
    started.any(|id| !run_state.delivers_nothing(id) && is_in_body(pipeline, loop_id, id))
}

/// The lap 1 of the closed `loop` nodes that `node_id` enters by starting: another
/// branch than their `in` port led into their body. Their `break`, their next laps
/// and their `done` then work as if they had been entered by it.
pub(super) fn loops_entered_through(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let loops = pipeline
        .nodes
        .iter()
        .filter(|n| n.node_type == NodeType::Loop && !run_state.loop_states.contains_key(&n.id))
        .filter(|n| is_in_body(pipeline, &n.id, node_id));
    loops
        .map(|n| SchedulerAction::LoopIterStarted {
            loop_node_id: n.id.clone(),
            iter: 1,
            max_iter: resolve_max_iter(n, resolved_vars),
        })
        .collect()
}

pub fn evaluate_loop_body_completion(
    pipeline: &PipelineDef,
    run_state: &RunState,
    loop_node_id: &str,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let mut actions = Vec::new();

    let loop_node = match pipeline.nodes.iter().find(|n| n.id == loop_node_id) {
        Some(n) if n.node_type == NodeType::Loop => n,
        _ => return actions,
    };

    let loop_state = match run_state.loop_states.get(loop_node_id) {
        Some(ls) => ls,
        None => return actions,
    };

    // Break is unconditional termination — skip the body completion check.
    if loop_state.break_received {
        actions.push(SchedulerAction::LoopDone {
            loop_node_id: loop_node_id.to_string(),
        });
        fire_done_port(pipeline, run_state, loop_node_id, &mut actions);
        return actions;
    }

    let body_nodes = match graph_resolver::compute_body_subgraph(pipeline, loop_node_id) {
        Ok(nodes) => nodes,
        Err(_) => return actions,
    };

    let current_iter = loop_state.current_iter;

    let all_body_done = body_nodes.iter().all(|node_id| {
        run_state
            .nodes
            .get(node_id)
            .is_some_and(|n| n.status.is_settled_complete() && n.iter >= current_iter)
    });

    if !all_body_done {
        return actions;
    }

    let max_iter = resolve_max_iter(loop_node, resolved_vars);

    if current_iter >= max_iter {
        actions.push(SchedulerAction::LoopMaxReached {
            loop_node_id: loop_node_id.to_string(),
            max_iter,
        });
        actions.push(SchedulerAction::LoopDone {
            loop_node_id: loop_node_id.to_string(),
        });
        fire_done_port(pipeline, run_state, loop_node_id, &mut actions);
    } else {
        let next_iter = current_iter + 1;
        actions.push(SchedulerAction::LoopIterStarted {
            loop_node_id: loop_node_id.to_string(),
            iter: next_iter,
            max_iter,
        });

        for edge in &pipeline.edges {
            if edge.source.node == loop_node_id && edge.source.carries("body") {
                actions.push(SchedulerAction::Spawn {
                    node_id: edge.target.node.clone(),
                    iter: next_iter,
                });
            }
        }
    }

    actions
}

/// What the loops already done ask for, replayed for the end of the Run
/// ([`end_reached_action`]): the generic routing starts from a node that ran,
/// and a `loop` node never does.
pub(super) fn replay_done_loops(
    pipeline: &PipelineDef,
    run_state: &RunState,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    pipeline
        .nodes
        .iter()
        .filter(|n| run_state.loop_states.get(&n.id).is_some_and(|ls| ls.done))
        .flat_map(|n| evaluate_loop_body_completion(pipeline, run_state, &n.id, vars))
        .collect()
}

/// What the `done` port leads to. It is asked again at every completion once
/// the loop is done: a target already settled is not launched again, or its
/// launch, refused each time, would hold the end of a Run that waits for its
/// started nodes for ever ([`defer_end_for_started_nodes`]).
fn fire_done_port(
    pipeline: &PipelineDef,
    run_state: &RunState,
    loop_node_id: &str,
    actions: &mut Vec<SchedulerAction>,
) {
    for edge in &pipeline.edges {
        if edge.source.node == loop_node_id && edge.source.carries("done") {
            let target_id = &edge.target.node;
            let end_node_id = pipeline
                .nodes
                .iter()
                .find(|n| n.node_type == NodeType::End)
                .map(|n| n.id.as_str());

            if end_node_id == Some(target_id.as_str()) {
                actions.push(SchedulerAction::Complete);
            } else if !run_state
                .nodes
                .get(target_id)
                .is_some_and(|n| n.status.is_settled_complete())
            {
                actions.push(SchedulerAction::Spawn {
                    node_id: target_id.clone(),
                    iter: 1,
                });
            }
        }
    }
}
