//! The iteration of a node a fired forward edge spawns, if any.

use super::*;

/// Decides the iter for a generic forward spawn of `target_id` after `source_id`
/// completed — or `None` when the target must not spawn:
///
/// - never run → iter 1 (outside a region, or fed from outside it);
/// - fed by an on-demand node and already launched → never re-run (ADR-0086);
/// - already ran → re-run ONLY when the fired edge closes an emergent cycle (the
///   target reaches the source through forward edges), at `iter + 1`. Re-spawning
///   a node reached only by forward edges is the "feeder dragged into a lap" bug;
/// - a bounded-region member is never spawned past its effective `max_iter`;
/// - a member fed by a member of its region runs its producer's lap (never run,
///   invalidated by a Retry, or lagging), never a lap behind or ahead of it;
/// - a region entry a Retry upstream reset runs the region's current lap, the
///   one the relance de boucle opened;
/// - a pure self-edge is inert outside a region.
pub(super) fn forward_spawn_iter(
    pipeline: &PipelineDef,
    run_state: &RunState,
    source_id: &str,
    target_id: &str,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
) -> Option<i64> {
    if source_id == target_id {
        return None;
    }

    let proposed = match run_state.nodes.get(target_id) {
        None => 1,
        // ADR-0086: an on-demand node serves a downstream not launched yet; a
        // downstream already launched is not relaunched — Retry on it is the
        // explicit gesture, a cascade down to `End` is not.
        Some(_)
            if pipeline
                .nodes
                .iter()
                .any(|n| n.id == source_id && n.on_demand) =>
        {
            return None;
        }
        Some(ts) => {
            if graph_resolver::reaches(pipeline, target_id, source_id) {
                ts.iter + 1
            } else {
                return None;
            }
        }
    };

    let member_region = crate::domain::loop_region::bounded_region_for_member(pipeline, target_id);
    if let Some(region) = member_region {
        // Honour a live `set_region_max_iter` raise here too: on the YAML bound,
        // the region head would re-enter but its body node would refuse the new lap.
        let max = effective_region_max_iter(run_state, region, resolved_vars);
        let entry = graph_resolver::region_entry(pipeline, &region.members);

        // The relance de boucle (`loop_relap`): a Retry upstream reset the
        // region's entry and opened the region's next lap. The entry, fed from
        // outside, runs that lap, never lap 1 again: lap 1's back-edge would be
        // dropped as stale and the Run would stall. `invalidated` tells a reset
        // entry from one never run.
        if Some(target_id) == entry.as_deref()
            && !region.members.iter().any(|m| m == source_id)
            && !run_state.nodes.contains_key(target_id)
            && run_state.invalidated.contains(target_id)
        {
            if let Some(ls) = run_state.loop_states.get(region.id.as_str()) {
                return (ls.current_iter <= max).then_some(ls.current_iter);
            }
        }

        if proposed > max {
            return None;
        }

        // A member fed by a member of its region runs its producer's lap, the
        // region's lap: whether it never ran (it runs on some laps only), a Retry
        // of its producer invalidated it, or it lags by one lap or more. A member
        // on another lap would complete with a back-edge `handle_region_reentry`
        // drops as stale (#1072). Fire only while the target is behind:
        // `reopen_run` re-fires every completed member's edges in one pass, and a
        // target that already caught up would be re-spawned a lap ahead of the
        // source's output. The region entry is fed by the re-entry edge, whose
        // lap the loop's routing decides.
        if region.members.iter().any(|m| m == source_id) && Some(target_id) != entry.as_deref() {
            let source_iter = run_state.nodes.get(source_id).map(|n| n.iter).unwrap_or(1);
            return match run_state.nodes.get(target_id) {
                Some(ts) if ts.iter >= source_iter => None,
                _ => (source_iter <= max).then_some(source_iter),
            };
        }
    }

    Some(proposed)
}
