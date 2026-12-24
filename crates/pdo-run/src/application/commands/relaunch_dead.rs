//! What `reopen_run` starts again itself: the nodes whose session died on a
//! Run that is not finished (ADR-0049), each at its own lap.
//!
//! The Run of a dead session is parked at the END of its projection: when the
//! `reopen_run` event is applied it still reads `Running`, and drops nothing.
//! Dropping the nodes there would lose their lap (a loop would start again at
//! lap 1, a collection would lose its finished laps), so they are started from
//! here. On a finished Run the projection has already dropped them: nothing is
//! left to relaunch, and the scheduler drives them.

use super::*;
use crate::domain::state::{NodeStatus, RunState};

/// The `(node, lap)` pairs of `run` whose session died, or that a person
/// stopped, sorted.
///
/// A plain node has one lap at a time: its current one. A member of an open
/// collection fans out, so each of its interrupted laps counts, whatever its
/// siblings do; a stopped member waits for a Retry, as on a finished Run.
pub(super) fn dead_iterations(run: &RunState) -> Vec<(String, i64)> {
    let mut dead = std::collections::BTreeSet::new();
    for (id, node) in &run.nodes {
        let mut collections = run
            .collection_states
            .values()
            .filter(|c| c.governs(id))
            .peekable();
        let member = collections.peek().is_some();
        if collections.any(|c| !c.done) {
            dead.extend(
                node.iterations
                    .iter()
                    .filter(|lap| lap.status == NodeStatus::Interrupted)
                    .map(|lap| (id.clone(), lap.iter)),
            );
        }
        let current = match node.status {
            // Already listed above, unless its launch failed before the lap
            // opened a row.
            NodeStatus::Interrupted => !dead.iter().any(|(n, _)| n == id),
            NodeStatus::Stopped => !member,
            _ => false,
        };
        if current {
            dead.insert((id.clone(), node.iter));
        }
    }
    dead.into_iter().collect()
}

/// Start every dead lap of `run_id` again, over its partial artifacts, as
/// `restart_node` does for one. To call once the Run is reopened, before the
/// scheduler re-evaluates it: it then sees these nodes live.
pub(super) async fn relaunch_dead_nodes(state: &Runs, run_id: &str) -> ReEvalSummary {
    let mut summary = ReEvalSummary::default();
    // A Retry stops its node before it resets it: that node is not dead.
    let _advance = state.begin_advance(run_id).await;
    let Some((_, run)) = reload_run_state(state, run_id).await else {
        return summary;
    };
    if dead_iterations(&run).is_empty() {
        return summary;
    }
    // CORE-388: off a lost Runner first, before anything is killed or started.
    if let Err(reason) = Box::pin(state.relaunch_elsewhere(run_id)).await {
        summary.skipped.push(reason);
        return summary;
    }
    let Some((events, run)) = reload_run_state(state, run_id).await else {
        return summary;
    };
    let pipeline_path = resolve_run_pipeline_path(state, &run);
    let Ok(yaml) = std::fs::read_to_string(&pipeline_path) else {
        summary.skipped.push("pipeline file unreadable".into());
        return summary;
    };
    let Ok(parsed) = pipeline::parse_pipeline(&yaml) else {
        summary.skipped.push("pipeline failed to parse".into());
        return summary;
    };
    let pipeline = parsed.pipeline;
    let worktree_dir = crate::application::paths::run_worktree(state, &run);
    let spawn_ctx = SpawnContext {
        pipeline: &pipeline,
        run_id,
        pipeline_path: &pipeline_path,
        worktree_dir: &worktree_dir,
        artifacts_dir: &worktree_dir.join(".pdo").join("artifacts"),
        resolved_vars: &resolve_run_variables(&pipeline, &events),
        repo_root: &effective_repo_root(state, &run),
    };

    for (node_id, iter) in dead_iterations(&run) {
        let Some(node) = pipeline.nodes.iter().find(|n| n.id == node_id) else {
            summary.skipped.push(format!(
                "node '{node_id}' is no longer in the run's pipeline"
            ));
            continue;
        };
        // Read again before each kill: a launch takes seconds, and a person may
        // have restarted this node meanwhile.
        let Some((_, now)) = reload_run_state(state, run_id).await else {
            break;
        };
        if !dead_iterations(&now).contains(&(node_id.clone(), iter)) {
            continue;
        }
        // A launch that failed before its lap opened reads as the lap before
        // it, which may be live or done: neither is killed nor run again.
        if let Some(reason) = transition_guard::spawn_superfluous(&now, &node_id, iter) {
            summary.skipped.push(reason);
            continue;
        }
        // An interruption by the output validation leaves its session alive.
        state.runner().kill_node_session(
            run_id,
            &pdo_session::domain::names::node_session_name(run_id, &node_id, iter),
            !now.sandbox.is_off(),
        );
        let outcome = Box::pin(spawn_node(
            SpawnDeps::from_state(state),
            &spawn_ctx,
            node,
            iter,
        ))
        .await;
        info!("reopen_run: {node_id} iter {iter} in run {run_id} -> {outcome:?}");
        summary.record_spawn(&node_id, iter, outcome);
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::{Event, EventKind};
    use pretty_assertions::assert_eq;

    fn ev(kind: EventKind, node: &str, iter: i64) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-01-01T00:00:00Z".into(),
            kind,
            node_id: Some(node.into()),
            iter: Some(iter),
            payload: None,
        }
    }

    fn run_event(kind: EventKind, payload: serde_json::Value) -> Event {
        Event {
            node_id: None,
            iter: None,
            payload: Some(payload),
            ..ev(kind, "", 0)
        }
    }

    /// `dead_iterations` of a Run where `fan` is a collection of three.
    fn dead(events: &[(EventKind, &str, i64)], closed: bool) -> Vec<(String, i64)> {
        let mut log = vec![
            run_event(
                EventKind::RunStarted,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            run_event(
                EventKind::CollectionStarted,
                serde_json::json!({
                    "region_id": "items", "entry": "fan", "members": ["fan"], "total_items": 3
                }),
            ),
        ];
        log.extend(events.iter().map(|(k, n, i)| ev(k.clone(), n, *i)));
        if closed {
            log.push(run_event(
                EventKind::CollectionDone,
                serde_json::json!({ "region_id": "items" }),
            ));
        }
        dead_iterations(&projection::project(&log).unwrap())
    }

    fn laps(expected: &[(&str, i64)]) -> Vec<(String, i64)> {
        expected.iter().map(|(n, i)| (n.to_string(), *i)).collect()
    }

    use EventKind::{
        NodeCompleted as Done, NodeInterrupted as Died, NodeStarted as Up, NodeStopped as Stopped,
    };

    #[test]
    fn interrupted_and_stopped_nodes_are_listed_sorted_and_nothing_else() {
        let events = [
            (Up, "z", 1),
            (Died, "z", 1),
            (Up, "s", 1),
            (Stopped, "s", 1),
            // Its launch failed before `node_started`: no lap row.
            (Died, "a", 1),
            (Up, "done", 1),
            (Done, "done", 1),
            (Up, "live", 1),
        ];
        assert_eq!(dead(&events, false), laps(&[("a", 1), ("s", 1), ("z", 1)]));
    }

    #[test]
    fn a_plain_node_is_listed_at_its_current_lap_only() {
        let events = [(Up, "w", 1), (Died, "w", 1), (Up, "w", 2), (Died, "w", 2)];
        assert_eq!(dead(&events, false), laps(&[("w", 2)]));
    }

    #[test]
    fn each_interrupted_lap_of_an_open_collection_is_listed() {
        let started = [(Up, "fan", 1), (Up, "fan", 2), (Up, "fan", 3)];
        let after = |more: &[(EventKind, &'static str, i64)]| {
            dead(&[started.as_slice(), more].concat(), false)
        };
        assert_eq!(
            after(&[(Done, "fan", 1), (Died, "fan", 3), (Died, "fan", 2)]),
            laps(&[("fan", 2), ("fan", 3)])
        );
        // One lap relaunched: the node runs, its sibling is still dead.
        assert_eq!(
            after(&[(Died, "fan", 2), (Died, "fan", 3), (Up, "fan", 2)]),
            laps(&[("fan", 3)])
        );
        assert_eq!(after(&[(Stopped, "fan", 3)]), laps(&[]));
    }

    #[test]
    fn a_closed_collection_has_no_lap_left_to_start() {
        let events = [
            (Up, "fan", 1),
            (Died, "fan", 1),
            (Up, "fan", 2),
            (Done, "fan", 2),
        ];
        assert_eq!(dead(&events, true), laps(&[]));
    }
}
