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
/// - the effective `max_iter` of a bounded region holds back its next lap only: a
///   lap that started goes to its end, though its cap was lowered under it;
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

    // Skipped at every lap so far, a member is one that never ran.
    let skipped_so_far = run_state.delivers_nothing(target_id)
        && crate::domain::loop_region::bounded_region_for_member(pipeline, target_id)
            .is_some_and(|region| entry(pipeline, region) != Some(target_id));
    let proposed = match run_state.nodes.get(target_id) {
        None => 1,
        Some(_) if skipped_so_far => 1,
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
        let last_lap = last_lap_to_run(pipeline, run_state, region, resolved_vars);
        let entry = graph_resolver::region_entry(pipeline, &region.members);

        // The relance de boucle (`loop_relap`): a Retry upstream reset the
        // region's entry and opened the region's next lap. The entry, fed from
        // outside, runs that lap, never lap 1 again: lap 1's back-edge would be
        // dropped as stale and the Run would stall. `invalidated` tells a reset
        // entry from one never run. That lap is open: no cap lowered since holds it.
        if Some(target_id) == entry.as_deref()
            && !region.members.iter().any(|m| m == source_id)
            && !run_state.nodes.contains_key(target_id)
            && run_state.invalidated.contains(target_id)
        {
            if let Some(ls) = run_state.loop_states.get(region.id.as_str()) {
                return Some(ls.current_iter);
            }
        }

        // Fed from outside, a member that never ran joins the lap in progress: at
        // lap 1, its back-edge would be dropped as stale.
        let never_ran =
            !run_state.nodes.contains_key(target_id) || run_state.delivers_nothing(target_id);
        if Some(target_id) != entry.as_deref() && !is_member(region, source_id) && never_ran {
            let lap = lap_in_progress(pipeline, run_state, region);
            let is_behind = run_state.nodes.get(target_id).is_none_or(|n| n.iter < lap);
            return (is_behind && lap <= last_lap).then_some(lap);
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
                _ => (source_iter <= last_lap).then_some(source_iter),
            };
        }

        // A new lap, asked for from outside. Honour a live `set_region_max_iter`.
        if proposed > effective_region_max_iter(run_state, region, resolved_vars) {
            return None;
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

    /// #1072: a member that runs for the first time on lap 2 runs lap 2, or its
    /// back-edge is dropped as stale and the Run stalls.
    #[test]
    fn a_member_never_run_runs_the_lap_of_its_producer() {
        let mut s = RunState::new("run-1".into(), "lap-loop".into());
        s.nodes
            .insert("w".into(), node("w", &[(1, DONE), (2, DONE)]));

        assert_eq!(
            forward_spawn_iter(&pipeline(), &s, "w", "c", &HashMap::new()),
            Some(2)
        );
    }

    /// A member that skipped a lap catches up to its producer's lap, never the
    /// lap after its own last one.
    #[test]
    fn a_member_several_laps_behind_runs_the_lap_of_its_producer() {
        let mut s = RunState::new("run-1".into(), "lap-loop".into());
        s.nodes
            .insert("w".into(), node("w", &[(1, DONE), (2, DONE), (3, DONE)]));
        s.nodes.insert("c".into(), node("c", &[(1, DONE)]));
        s.region_max_iter_overrides.insert("lap".into(), 5);

        assert_eq!(
            forward_spawn_iter(&pipeline(), &s, "w", "c", &HashMap::new()),
            Some(3)
        );
    }

    /// `reopen_run` re-fires a member already at its producer's lap: no spawn.
    #[test]
    fn a_member_caught_up_with_its_producer_is_not_spawned_again() {
        let mut s = RunState::new("run-1".into(), "lap-loop".into());
        s.nodes
            .insert("w".into(), node("w", &[(1, DONE), (2, DONE)]));
        s.nodes
            .insert("c".into(), node("c", &[(1, DONE), (2, DONE)]));

        assert_eq!(
            forward_spawn_iter(&pipeline(), &s, "w", "c", &HashMap::new()),
            None
        );
    }

    /// The loop opened lap 3, then its bound was lowered to 2: the members run that
    /// lap to its end, whether they ran before or not. A lap the loop never opened,
    /// `w` started by hand past the bound, leads nowhere.
    #[test]
    fn a_member_runs_past_the_bound_of_its_region_the_lap_that_started_alone() {
        for ran in [&[][..], &[(1, DONE), (2, DONE)]] {
            for (opened, runs) in [(3, Some(3)), (2, None)] {
                let mut s = relapped(opened);
                s.region_max_iter_overrides.insert("lap".into(), 2);
                s.nodes
                    .insert("w".into(), node("w", &[(1, DONE), (2, DONE), (3, DONE)]));
                if !ran.is_empty() {
                    s.nodes.insert("c".into(), node("c", ran));
                }
                assert_eq!(
                    forward_spawn_iter(&pipeline(), &s, "w", "c", &HashMap::new()),
                    runs,
                    "lap {opened} opened, `c` ran {}",
                    ran.len()
                );
            }
        }
        let mut s = RunState::new("run-1".into(), "lap-loop".into());
        s.nodes
            .insert("w".into(), node("w", &[(1, DONE), (2, DONE)]));
        assert_eq!(
            forward_spawn_iter(&pipeline(), &s, "w", "c", &HashMap::new()),
            Some(2),
            "lap 2 is the bound itself"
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

    fn relapped(lap: i64) -> RunState {
        let mut s = RunState::new("run-1".into(), "lap-loop".into());
        s.invalidated.insert("w".into());
        s.loop_states.insert(
            "lap".into(),
            crate::domain::state::LoopState {
                loop_node_id: "lap".into(),
                current_iter: lap,
                max_iter: 4,
                break_received: false,
                done: false,
            },
        );
        s.region_max_iter_overrides.insert("lap".into(), 4);
        s
    }

    /// A Retry upstream reset the entry while the loop opened lap 3 of 4: it
    /// runs lap 3, never lap 1.
    #[test]
    fn an_entry_reset_by_a_retry_upstream_runs_the_current_lap() {
        assert_eq!(
            forward_spawn_iter(&pipeline(), &relapped(3), "start", "w", &HashMap::new()),
            Some(3)
        );
    }

    /// The cap was lowered to 4 since the Retry opened lap 5: that lap runs.
    #[test]
    fn an_entry_reset_past_the_cap_runs_the_lap_the_retry_opened() {
        assert_eq!(
            forward_spawn_iter(&pipeline(), &relapped(5), "start", "w", &HashMap::new()),
            Some(5)
        );
    }

    /// Absent but never reset: lap 1. A Cancel in lap 2 then a Reopen does not come
    /// here: its node starts again at its own lap.
    #[test]
    fn an_entry_absent_without_a_reset_keeps_lap_1() {
        let mut s = relapped(3);
        s.invalidated.clear();
        assert_eq!(
            forward_spawn_iter(&pipeline(), &s, "start", "w", &HashMap::new()),
            Some(1)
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
