//! Whether a branch the Run did not take can still be taken: it comes from a
//! bounded loop out of laps, which a raised cap sends round again.

use super::*;
use crate::domain::loop_region::{
    bounded_region_for_member, collection_region_for_member, collection_resolved,
    exhaustion_outcome, ExhaustionOutcome, RegionRuntime,
};
use crate::domain::state::NodeState;
use pdo_pipeline::domain::pipeline::LoopRegion;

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
