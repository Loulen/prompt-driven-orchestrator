//! The nodes a Run can spawn now, and the ones the session cap holds `waiting`.

use crate::domain::graph_resolver;
use crate::domain::state::NodeStatus;
use crate::domain::state::RunState;
use pdo_pipeline::domain::pipeline::PipelineDef;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadySpawn {
    pub node_id: String,
    pub iter: i64,
}

pub fn compute_ready_to_spawn(pipeline: &PipelineDef, run_state: &RunState) -> Vec<ReadySpawn> {
    graph_resolver::ready_nodes(pipeline, run_state)
        .into_iter()
        .filter(|node_id| match run_state.nodes.get(node_id) {
            None => true,
            Some(n) => n.status.is_settled_complete(),
        })
        .map(|node_id| {
            let iter = reset_member_lap(pipeline, run_state, &node_id).unwrap_or(1);
            ReadySpawn { node_id, iter }
        })
        .collect()
}

/// The lap a member of a bounded loop already entered runs once a Retry reset
/// it: the loop's current lap, the one its producer's routing spawns it at
/// (`forward_spawn_iter`). Lap 1 would race that spawn, and a lap 1 that won
/// would see its back-edge dropped as stale: the Run would stall (a Retry
/// upstream of the loop opens its next lap, CORE-681). `None`: not a reset
/// member of an entered loop, lap 1 as before.
pub(crate) fn reset_member_lap(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
) -> Option<i64> {
    if !run_state.invalidated.contains(node_id) {
        return None;
    }
    let region = crate::domain::loop_region::bounded_region_for_member(pipeline, node_id)?;
    run_state
        .loop_states
        .get(region.id.as_str())
        .map(|ls| ls.current_iter)
}

/// Drop from `ready` the nodes still held by a bounded loop's guarded exit,
/// read off every completed producer's frontmatter (ADR-0082). The projection
/// alone leaves a window open: a member settled on a FAIL lap whose routing has
/// not appended the next lap yet looks idle, so [`compute_ready_to_spawn`] reads
/// its exit as decided. Its own back-edge says the loop goes on: the node is
/// held, and the loop's routing starts it once the loop exits — PASS,
/// exhaustion, `end_region` or a `force_route` release it
/// ([`super::liveness::bounded_loop_still_iterating`]).
pub fn hold_pending_loop_exits(
    pipeline: &PipelineDef,
    run_state: &RunState,
    ready: Vec<ReadySpawn>,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<ReadySpawn> {
    ready
        .into_iter()
        .filter(|r| {
            !loop_exit_pending_into(pipeline, run_state, &r.node_id, frontmatter_by_node, vars)
        })
        .collect()
}

/// Is a guarded edge into `node_id` fed by a settled bounded-loop member that
/// may still fire it on a later lap ([`super::liveness::loop_exit_pending`])?
/// Feedback edges (the producer downstream of the node) are no precondition.
fn loop_exit_pending_into(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> bool {
    pipeline
        .edges
        .iter()
        .filter(|e| e.target.node == node_id && (e.when.is_some() || e.is_else))
        .map(|e| e.source.node.as_str())
        .filter(|src| *src != node_id && !graph_resolver::reaches(pipeline, node_id, src))
        .filter(|src| {
            run_state
                .nodes
                .get(*src)
                .is_some_and(|n| n.status.is_settled_complete())
        })
        .any(|src| {
            super::liveness::loop_exit_pending(
                pipeline,
                run_state,
                src,
                node_id,
                frontmatter_by_node,
                vars,
            )
        })
}

/// Nodes currently throttled into the `Waiting` state for this run.
///
/// These already exist in the run state (so [`compute_ready_to_spawn`] skips
/// them) but hold no session yet. The dispatcher retries them against the
/// session cap whenever a slot may have freed (admission control, #159).
pub fn waiting_nodes(run_state: &RunState) -> Vec<ReadySpawn> {
    let mut waiting: Vec<ReadySpawn> = run_state
        .nodes
        .values()
        .filter(|n| n.status == NodeStatus::Waiting)
        .map(|n| ReadySpawn {
            node_id: n.node_id.clone(),
            iter: n.iter,
        })
        .collect();
    // Deterministic order so retries are reproducible regardless of HashMap
    // iteration order.
    waiting.sort_by(|a, b| a.node_id.cmp(&b.node_id).then(a.iter.cmp(&b.iter)));
    waiting
}
