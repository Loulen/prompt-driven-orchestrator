//! The bounded loops that already left: who closed their last lap, and what
//! their exit asks for, replayed.

use super::*;

/// How the bounded loops that already left were left, replayed for the end of
/// the Run ([`end_reached_action`]): the exit is decided by the member that
/// closes the lap, with its frontmatter, and may start from another one, whose
/// own routing knows nothing of it.
///
/// Only a member settled at the region's current lap closes it: one left behind
/// (a fixer that runs on some laps only) has a back-edge that fired for a lap
/// already taken. A member with a forced route of its own closes nothing: the
/// route replaced its back-edge.
pub(super) fn replay_left_loops(
    pipeline: &PipelineDef,
    run_state: &RunState,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<SchedulerAction> {
    let empty = HashMap::new();
    let mut actions = Vec::new();
    let laps = Laps::new(pipeline, run_state, frontmatter_by_node, vars);
    for region in &pipeline.loops {
        for (settled, entry) in closing_members(laps, region) {
            let member = settled.node_id.as_str();
            actions.extend(handle_region_reentry(
                pipeline,
                run_state,
                region,
                entry,
                member,
                settled.iter,
                frontmatter_by_node.get(member).unwrap_or(&empty),
                frontmatter_by_node,
                vars,
            ));
        }
    }
    actions
}

/// The members whose back-edge fired at the region's current lap, each with the
/// entry it asks another lap of ([`replay_left_loops`]).
pub(super) fn closing_members<'a>(
    laps: Laps<'a>,
    region: &pdo_pipeline::domain::pipeline::LoopRegion,
) -> Vec<(&'a crate::domain::state::NodeState, &'a str)> {
    let (pipeline, run_state, empty) = (laps.pipeline, laps.run_state, HashMap::new());
    let lap = run_state
        .loop_states
        .get(region.id.as_str())
        .map_or(1, |ls| ls.current_iter);
    let settled = region.members.iter().filter_map(|member| {
        run_state.nodes.get(member.as_str()).filter(|n| {
            n.status.is_settled_complete()
                && !n.pruned
                && n.iter >= lap
                && !run_state.forced_routes.contains_key(member.as_str())
        })
    });
    settled
        .filter_map(|node| {
            let fields = laps.frontmatter_by_node.get(&node.node_id);
            let outgoing: Vec<_> = pipeline
                .edges
                .iter()
                .filter(|e| e.source.node == node.node_id)
                .collect();
            let guard_vars = vars_under_cap(run_state, region, laps.vars);
            let fired = edge_router::fired_edges(
                &outgoing,
                fields.unwrap_or(&empty),
                &guard_vars,
                node.iter,
            );
            let back_edge = fired.into_iter().find(|e| {
                // `None` for a collection: its barrier is replayed apart.
                crate::domain::loop_region::bounded_region_reentered_by_edge(
                    pipeline,
                    &node.node_id,
                    &e.target.node,
                )
                .is_some_and(|r| r.id == region.id)
            });
            back_edge.map(|e| (node, e.target.node.as_str()))
        })
        .collect()
}
