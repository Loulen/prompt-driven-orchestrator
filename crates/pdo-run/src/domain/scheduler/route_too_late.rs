//! A route forced to a node whose next node already ran comes too late: that node
//! ran without the target and will not read it. The route is refused, and nothing
//! runs again (ADR draft-route-forcee-et-attente).

use super::*;
use crate::domain::loop_region::{
    bounded_reentry_edges, bounded_region_for_member, collection_region_for_member,
};
use crate::domain::state::{NodeState, NodeStatus};
use pdo_pipeline::domain::pipeline::LoopRegion;

/// The nodes an edge of `target` leads to that already ran in the lap in progress,
/// or are at work, in the order of the pipeline. Neither `End`, which is no work,
/// nor a node that leads to `target`: it ran before it, not without it.
pub fn already_ran_after(
    pipeline: &PipelineDef,
    run_state: &RunState,
    target: &str,
) -> Vec<String> {
    let edges = pipeline.edges.iter().filter(|e| e.source.node == target);
    let next: HashSet<&str> = edges.map(|e| e.target.node.as_str()).collect();
    let back_edges = bounded_reentry_edges(pipeline);
    let leads_to_target = |id: &str| {
        id == target
            || graph_resolver::downstream_subgraph_excluding(pipeline, id, &back_edges)
                .contains(target)
    };
    let nodes = pipeline.nodes.iter().map(|n| &n.id);
    nodes
        .filter(|id| next.contains(id.as_str()) && !is_end(pipeline, id))
        .filter(|id| has_run(pipeline, run_state, id) && !leads_to_target(id))
        .cloned()
        .collect()
}

/// Why the route forced to `target` is refused when the nodes `ran` of
/// [`already_ran_after`] ran, and the gesture that runs `target` all the same. What
/// that one does to the nodes after it depends on its state: not said here.
pub fn too_late_reason(
    pipeline: &PipelineDef,
    run_state: &RunState,
    target: &str,
    ran: &[String],
) -> String {
    let named = |id: &str| closed_loop::named(pipeline, id);
    let ran: Vec<String> = ran.iter().map(|id| named(id)).collect();
    let without = if has_run(pipeline, run_state, target) {
        ""
    } else {
        " without it"
    };
    let node = pipeline.nodes.iter().find(|n| n.id == target);
    let name = node
        .map(|n| n.name.as_str())
        .filter(|name| !name.is_empty());
    format!(
        "The route to {} is refused: {} already ran{without}. To run '{}', use its ▶ \
         (pdo node start {} {target}).",
        named(target),
        ran.join(", "),
        name.unwrap_or(target),
        run_state.run_id,
    )
}

/// Has `id` run the lap in progress to its end, or is it at work in it, a wait for
/// a session slot included? Skipped, failed or stopped, it has not: the route, or a
/// Retry, can still play it.
fn has_run(pipeline: &PipelineDef, run_state: &RunState, id: &str) -> bool {
    if let Some(region) = collection_region_for_member(pipeline, id) {
        return has_played(run_state, region, id);
    }
    let lap = bounded_region_for_member(pipeline, id)
        .map_or(1, |region| lap_in_progress(pipeline, run_state, region));
    run_state.nodes.get(id).is_some_and(|node| {
        node.iter >= lap && (node.status == NodeStatus::Completed || is_at_work(node))
    })
}

/// The same for a `member` of the collection `region`: every item ended, an empty
/// list included, or one is at work.
fn has_played(run_state: &RunState, region: &LoopRegion, member: &str) -> bool {
    let fanned_out = run_state.collection_states.get(region.id.as_str());
    fanned_out.is_some_and(|c| c.done) || run_state.nodes.get(member).is_some_and(is_at_work)
}

fn is_at_work(node: &NodeState) -> bool {
    !node.laps_at_work().is_empty() || !node.waiting_laps().is_empty()
}
