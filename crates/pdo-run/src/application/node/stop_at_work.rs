//! Stop what is still at work in a Run about to end without it: a cancel, a
//! halt, and every other end (`scheduler::run_end`), or the Run that is over
//! would show it `running` for ever.

use anyhow::Context;

use crate::application::events::append_event;
use crate::application::node::primitives::{self, StopNodeParams};
use crate::application::node::reap::{freeze_node_pane, reap_node_session};
use crate::domain::state::{LapAtWork, RunState};
use crate::Runs;

/// Stop every iteration of `run` that holds a session, `reason` on each stop:
/// recorded first, then the sessions are reaped, panes frozen (CORE-526). Never
/// failed (ADR-0009). Answers the nodes stopped, sorted.
///
/// An error is a stop the log does not hold: what comes after it is still at
/// work, its session untouched.
pub async fn stop_nodes_at_work(
    state: &Runs,
    run: &RunState,
    reason: &str,
) -> anyhow::Result<Vec<String>> {
    let mut stopped = Vec::new();
    let recorded = record_stops(state, run, reason, &mut stopped).await;
    reap_stopped(state, run, &stopped);
    recorded?;
    let mut nodes: Vec<String> = stopped.into_iter().map(|(node_id, _)| node_id).collect();
    nodes.dedup();
    Ok(nodes)
}

/// The first half of [`stop_nodes_at_work`]: record the stops, `stopped`
/// holding those the log took, an error included. Their sessions are still up.
pub async fn record_stops(
    state: &Runs,
    run: &RunState,
    reason: &str,
    stopped: &mut Vec<(String, i64)>,
) -> anyhow::Result<()> {
    for LapAtWork { node_id, iter, .. } in run.laps_at_work() {
        let stop = primitives::stop_node(&StopNodeParams {
            run_id: &run.run_id,
            node_id: &node_id,
            iter,
            reason,
        });
        for ev in &stop.events {
            append_event(state, ev)
                .await
                .with_context(|| format!("cannot record the stop of {node_id}"))?;
        }
        stopped.push((node_id, iter));
    }
    Ok(())
}

/// The second half: reap the sessions of the iterations `stopped`.
pub fn reap_stopped(state: &Runs, run: &RunState, stopped: &[(String, i64)]) {
    let run_dir = crate::application::paths::run_dir(state, run);
    let sandboxed = !run.sandbox.is_off();
    for (node_id, iter) in stopped {
        reap_node_session(state, &run_dir, &run.run_id, node_id, *iter, sandboxed);
    }
}

/// Save the terminal of what is at work in `run`, before the lock that writes
/// its end: that end starts the end-of-Run tidy, which kills the sessions
/// without saving theirs, and may come before [`reap_stopped`]. A session
/// that lives on is still read live.
pub fn freeze_at_work(state: &Runs, run: &RunState) {
    let run_dir = crate::application::paths::run_dir(state, run);
    for LapAtWork { node_id, iter, .. } in run.laps_at_work() {
        freeze_node_pane(state, &run_dir, &run.run_id, &node_id, iter);
    }
}
