//! Whether a branch the Run did not take can still be taken: it comes from a
//! bounded loop out of laps, which a raised cap sends round again. And what is
//! skipped no more once it does.

use super::*;
use crate::domain::loop_region::{
    bounded_reentry_edges, bounded_region_for_member, collection_region_for_member,
    collection_resolved, exhaustion_outcome, ExhaustionOutcome, RegionRuntime,
};
use crate::domain::state::NodeState;
use pdo_pipeline::domain::pipeline::{LoopKind, LoopRegion};

/// Is the collection `region` resolved for what its `member` feeds: its barrier
/// fired, or its branch is not taken and cannot be any more? A loop parked out of
/// laps skips what follows it, and yet one more lap may run the items: what they
/// feed waits, or it would run without them, and never again (CORE-722).
pub(super) fn collection_settled(laps: Laps<'_>, region: &LoopRegion, member: &str) -> bool {
    collection_resolved(region, member, laps.run_state)
        && (laps
            .run_state
            .collection_states
            .contains_key(region.id.as_str())
            || !may_still_be_taken(laps, member))
}

/// Does a collection that may still run hold `node_id`, a node the readiness
/// sweep found ready? The projection alone does not tell a loop parked out of
/// laps from one that left ([`collection_settled`]).
pub(super) fn held_by_an_untaken_collection(laps: Laps<'_>, node_id: &str) -> bool {
    let mut edges = laps.pipeline.edges.iter();
    edges.any(|e| {
        let source = e.source.node.as_str();
        e.target.node == node_id
            && collection_region_for_member(laps.pipeline, source)
                .is_some_and(|region| !collection_settled(laps, region, source))
    })
}

/// Can `skipped`, a node pruned with its branch, still run: is it, through nodes
/// pruned like it, on the way out of a loop that waits for more laps?
fn may_still_be_taken(laps: Laps<'_>, skipped: &str) -> bool {
    let mut seen = HashSet::from([skipped]);
    let mut queue = vec![skipped];
    while let Some(target) = queue.pop() {
        for edge in laps
            .pipeline
            .edges
            .iter()
            .filter(|e| e.target.node == target)
        {
            let source = edge.source.node.as_str();
            if laps.run_state.is_pruned(source) {
                if seen.insert(source) {
                    queue.push(source);
                }
            } else if bounded_region_for_member(laps.pipeline, source)
                .is_some_and(|region| waits_for_more_laps(laps, region))
            {
                return true;
            }
        }
    }
    false
}

/// Did the bounded `region` end its last lap on a refusal no exit takes? Out of
/// laps, it is parked « exhausted — unrouted » and a raised cap sends it round
/// again; closed by `end_region`, it never laps. Reads the exits directly, never through [`handle_region_reentry`],
/// which asks whether their targets are ready.
fn waits_for_more_laps(laps: Laps<'_>, region: &LoopRegion) -> bool {
    let (run_state, empty) = (laps.run_state, HashMap::new());
    let vars = vars_under_cap(run_state, region, laps.vars);
    let is_refused = |settled: &NodeState| {
        let runtime = RegionRuntime {
            current_iter: settled.iter,
            ..RegionRuntime::new(effective_region_max_iter(run_state, region, laps.vars))
        };
        let fields = laps.frontmatter_by_node.get(&settled.node_id);
        let fields = fields.unwrap_or(&empty);
        exhaustion_outcome(laps.pipeline, region, &runtime, fields, &vars)
            == ExhaustionOutcome::Unrouted
    };
    let closed = run_state.loop_states.get(&region.id);
    !closed.is_some_and(|ls| ls.done)
        && !run_state.forced_routes.contains_key(region.id.as_str())
        && closing_members(laps, region)
            .iter()
            .any(|(settled, _)| is_refused(settled))
}

/// The skipped nodes the lap `lap` of the bounded loop `region_id`, about to
/// open, may lead to again: those after it that nothing but this loop held back.
/// They are taken back with the lap, whatever gave it: a skip left in place would
/// have the lap that passes lead nowhere, and the Run complete without them. A
/// node still dead for another reason stays skipped.
pub fn reopened_by_a_lap(
    pipeline: &PipelineDef,
    run_state: &RunState,
    region_id: &str,
    lap: i64,
    frontmatter_by_node: &HashMap<String, HashMap<String, serde_yaml::Value>>,
    vars: &HashMap<String, serde_yaml::Value>,
) -> Vec<String> {
    let mut run = run_state.clone();
    let mut regions = pipeline.loops.iter();
    let Some(region) = regions.find(|r| r.id == region_id && r.kind == LoopKind::Bounded) else {
        return Vec::new();
    };
    let back_edges = bounded_reentry_edges(pipeline);
    let mut reopened: Vec<String> = region
        .members
        .iter()
        .flat_map(|m| graph_resolver::downstream_subgraph_excluding(pipeline, m, &back_edges))
        .filter(|id| run.is_pruned(id) && !is_member(region, id))
        .collect();
    reopened.sort_unstable();
    reopened.dedup();
    if let Some(counter) = run.loop_states.get_mut(region_id) {
        counter.current_iter = lap;
    }
    for id in &reopened {
        run.nodes.remove(id);
    }
    // One that stays dead kills in turn what it alone leads to.
    loop {
        let dead = unreachable_nodes(pipeline, &run, frontmatter_by_node, vars);
        let before = reopened.len();
        reopened.retain(|id| !dead.iter().any(|(node, _)| node == id));
        if reopened.len() == before {
            return reopened;
        }
        for (id, _) in dead {
            if let Some(skipped) = run_state.nodes.get(&id) {
                run.nodes.insert(id, skipped.clone());
            }
        }
    }
}
