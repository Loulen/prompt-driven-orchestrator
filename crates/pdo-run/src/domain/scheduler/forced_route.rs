//! What a `force_route` changes for the nodes not launched yet (ADR-0011): the
//! route is what its source fires, in place of its `when:` edges.

use super::*;
use pdo_pipeline::domain::pipeline::{EdgeDef, LoopKind};

/// The edges `source`, a node that settled, fired when it last ended: those into
/// the target of its forced route when it has one, those its `when:` let through
/// otherwise.
pub(super) fn edges_fired_by<'a>(
    pipeline: &'a PipelineDef,
    run_state: &RunState,
    source: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<&'a EdgeDef> {
    let from_source = pipeline.edges.iter().filter(|e| e.source.node == source);
    if let Some(target) = run_state.forced_routes.get(source) {
        return from_source.filter(|e| e.target.node == *target).collect();
    }
    let outgoing: Vec<&EdgeDef> = from_source.collect();
    let empty = HashMap::new();
    let fields = frontmatter_by_node.get(source).unwrap_or(&empty);
    let iter = run_state.nodes.get(source).map_or(1, |n| n.iter);
    edge_router::fired_edges(&outgoing, fields, vars, iter)
}

/// Is `node_id`, not launched yet, about to be by a forced route, whatever its
/// own edges say (it may have none from the source)? Forced from a node: once
/// the Run launched the source, whose end routes there. Forced from a bounded
/// loop: while a member is at work, then if the loop left by the route.
///
/// Until the launch is on the log, a pruning pass must not take the target for a
/// branch not taken: a pruned node is settled, so the route would launch nothing.
/// A legacy `loop` or `switch` source is left out, as in [`forced_end_is_live`].
pub(super) fn a_forced_route_leads_to(
    pipeline: &PipelineDef,
    run_state: &RunState,
    node_id: &str,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> bool {
    let from_a_node = |source: &str| {
        let node = pipeline.nodes.iter().find(|n| n.id == source);
        node.is_some_and(|n| !matches!(n.node_type, NodeType::Loop | NodeType::Switch))
            && run_state.nodes.contains_key(source)
    };
    let from_a_loop = |source: &str| {
        let mut regions = pipeline.loops.iter();
        let Some(region) = regions.find(|r| r.id == source && r.kind == LoopKind::Bounded) else {
            return false;
        };
        let at_work = |m: &String| {
            let member = run_state.nodes.get(m.as_str());
            member.is_some_and(|n| !n.status.is_settled_complete())
        };
        region.members.iter().any(at_work)
            || replay_left_loops(pipeline, run_state, frontmatter_by_node, vars, Some(source))
                .iter()
                .any(|a| matches!(a, SchedulerAction::Spawn { node_id: id, .. } if id == node_id))
    };
    run_state
        .forced_routes
        .iter()
        .filter(|(_, target)| *target == node_id)
        .any(|(source, _)| from_a_node(source) || from_a_loop(source))
}
