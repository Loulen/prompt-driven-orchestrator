//! The iteration of a node a fired forward edge spawns, if any.

use super::*;

/// Decides the iter for a generic forward spawn of `target_id` after `source_id`
/// completed — or `None` when the target must not spawn:
///
/// - never run → iter 1;
/// - fed by an on-demand node and already launched → never re-run (ADR-0086);
/// - already ran → re-run ONLY when the fired edge closes an emergent cycle (the
///   target reaches the source through forward edges), at `iter + 1`. Re-spawning
///   a node reached only by forward edges is the "feeder dragged into a lap" bug;
/// - a bounded-region member is never spawned past its effective `max_iter`;
/// - a member fed by a member of its region runs its producer's lap, including
///   after a Retry on a later lap invalidated it;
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
        if proposed > max {
            return None;
        }

        // A member→member forward edge lifts the target to the source's lap. Fire
        // only while the target is genuinely a lap behind: `reopen_run` re-fires
        // every completed member's edges in one pass, and a target that already
        // caught up would be re-spawned a lap ahead of the source's output.
        if region.members.iter().any(|m| m == source_id) {
            let source_iter = run_state.nodes.get(source_id).map(|n| n.iter).unwrap_or(1);
            match run_state.nodes.get(target_id) {
                Some(ts) if ts.iter >= source_iter => return None,
                // A target the Retry of its producer on a later lap reset runs that
                // lap, never lap 1 again. A member never run yet (one that runs on
                // some laps only) keeps lap 1. The region entry is fed by the
                // re-entry edge, whose lap the loop's routing decides.
                None if run_state.invalidated.contains(target_id)
                    && Some(target_id)
                        != graph_resolver::region_entry(pipeline, &region.members).as_deref() =>
                {
                    return (source_iter <= max).then_some(source_iter);
                }
                _ => {}
            }
        }
    }

    Some(proposed)
}

#[cfg(test)]
mod tests {
    use super::super::convergence_tests::{node, DONE};
    use super::*;
    use crate::domain::state::RunState;

    /// `w -> c`, `c -> w` as the loop's re-entry, `c -> end` as its exit.
    const LOOP: &str = r#"
name: lap-loop
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: w, name: w, type: agent, outputs: [{ name: out }] }
  - { id: c, name: c, type: agent, outputs: [{ name: out }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: w, port: in }
  - source: { node: w, port: out }
    target: { node: c, port: in }
  - source: { node: c, port: out }
    target: { node: w, port: in }
    else: true
  - source: { node: c, port: out }
    target: { node: end, port: result }
    when: { iter: { gte: 2 } }
loops:
  - { id: lap, kind: bounded, members: [w, c], max_iter: 2 }
"#;

    fn pipeline() -> PipelineDef {
        pdo_pipeline::domain::pipeline::parse_pipeline(LOOP)
            .unwrap()
            .pipeline
    }

    /// A Retry of `w` on lap 2 invalidates `c`: `c` left the projection, yet it
    /// must run lap 2, the lap of its producer, never lap 1 again.
    #[test]
    fn a_member_invalidated_by_a_retry_runs_the_lap_of_its_producer() {
        let mut s = RunState::new("run-1".into(), "lap-loop".into());
        s.invalidated.insert("c".into());
        s.nodes
            .insert("w".into(), node("w", &[(1, DONE), (2, DONE)]));

        assert_eq!(
            forward_spawn_iter(&pipeline(), &s, "w", "c", &HashMap::new()),
            Some(2)
        );
    }

    #[test]
    fn a_member_never_run_keeps_lap_1_whatever_the_lap_of_its_producer() {
        let mut s = RunState::new("run-1".into(), "lap-loop".into());
        s.nodes
            .insert("w".into(), node("w", &[(1, DONE), (2, DONE)]));

        assert_eq!(
            forward_spawn_iter(&pipeline(), &s, "w", "c", &HashMap::new()),
            Some(1)
        );
    }

    #[test]
    fn a_member_one_lap_behind_is_lifted_to_the_lap_of_its_producer() {
        let mut s = RunState::new("run-1".into(), "lap-loop".into());
        s.nodes
            .insert("w".into(), node("w", &[(1, DONE), (2, DONE)]));
        s.nodes.insert("c".into(), node("c", &[(1, DONE)]));

        assert_eq!(
            forward_spawn_iter(&pipeline(), &s, "w", "c", &HashMap::new()),
            Some(2)
        );
    }

    #[test]
    fn the_first_lap_of_a_member_is_lap_1() {
        let mut s = RunState::new("run-1".into(), "lap-loop".into());
        s.nodes.insert("w".into(), node("w", &[(1, DONE)]));

        assert_eq!(
            forward_spawn_iter(&pipeline(), &s, "w", "c", &HashMap::new()),
            Some(1)
        );
    }
}
