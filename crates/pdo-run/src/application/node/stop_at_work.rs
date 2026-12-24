//! Stop what is still at work in a Run about to end without it: `cancel_run`,
//! and the halt of an edge into `End` with a `reason:`.

use anyhow::Context;

use crate::application::events::append_event;
use crate::application::node::primitives::{self, StopNodeParams};
use crate::application::node::reap::reap_node_session;
use crate::domain::state::{NodeStatus, RunState};
use crate::Runs;

/// Stop every iteration of `run` that holds a session, `reason` on each stop:
/// recorded first, then its session is reaped, pane frozen (CORE-526). Never
/// failed (ADR-0009). Answers the nodes stopped, sorted.
///
/// An error is a stop the log does not hold: what comes after it is still at
/// work, its session untouched.
pub async fn stop_nodes_at_work(
    state: &Runs,
    run: &RunState,
    reason: &str,
) -> anyhow::Result<Vec<String>> {
    let run_dir = crate::application::paths::run_dir(state, run);
    let sandboxed = !run.sandbox.is_off();
    let mut stopped = Vec::new();
    for (node_id, iter) in iterations_at_work(run) {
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
        reap_node_session(state, &run_dir, &run.run_id, &node_id, iter, sandboxed);
        stopped.push(node_id);
    }
    stopped.dedup();
    Ok(stopped)
}

/// The iterations of `run` that hold a session, sorted: the latest of each
/// node, and the laps a collection runs beside it. A node `waiting` for a slot
/// holds none, though its row may read `running` (CORE-527).
fn iterations_at_work(run: &RunState) -> Vec<(String, i64)> {
    let mut at_work: Vec<(String, i64)> = run
        .nodes
        .iter()
        .filter(|(_, node)| node.status != NodeStatus::Waiting)
        .flat_map(|(node_id, node)| {
            let latest = node.status.holds_session().then_some(node.iter);
            let laps = node
                .iterations
                .iter()
                .filter(|lap| lap.status.holds_session())
                .map(|lap| lap.iter);
            latest
                .into_iter()
                .chain(laps)
                .map(|iter| (node_id.clone(), iter))
        })
        .collect();
    at_work.sort();
    at_work.dedup();
    at_work
}
