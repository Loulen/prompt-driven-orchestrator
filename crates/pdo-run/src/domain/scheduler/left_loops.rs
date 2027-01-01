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
    let state = laps.run_state.loop_states.get(region.id.as_str());
    asking_for_a_lap_after(laps, region, state.map_or(1, |ls| ls.current_iter))
}

/// The members that ran `lap` and whose back-edge asks for the next one.
pub(super) fn asking_for_a_lap_after<'a>(
    laps: Laps<'a>,
    region: &pdo_pipeline::domain::pipeline::LoopRegion,
    lap: i64,
) -> Vec<(&'a crate::domain::state::NodeState, &'a str)> {
    let (pipeline, run_state, empty) = (laps.pipeline, laps.run_state, HashMap::new());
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
            let (id, own) = (&node.node_id, fields.unwrap_or(&empty));
            let vars = laps.vars;
            back_edge_fired_by(pipeline, run_state, region, id, node.iter, own, vars)
                .map(|e| (node, e.target.node.as_str()))
        })
        .collect()
}
