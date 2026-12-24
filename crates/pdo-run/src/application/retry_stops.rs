//! The sessions a Retry ends: those of every node it resets. The reset takes a
//! node off the projection, laps included, so a session left at work would run
//! on unseen in the tree the retried node starts again in.

use std::collections::BTreeSet;
use std::sync::Arc;

use tracing::error;

use crate::application::events::append_event;
use crate::application::node::primitives as node_primitives;
use crate::domain::state::RunState;
use crate::Runs;

/// Stop every lap of `nodes` that holds a session, and say whether one did.
/// All are recorded before the first session is killed (CORE-526): on a
/// provided Runner a kill may wait, and nothing must read the next ones as
/// dead or done meanwhile. A late `pdo complete` is then refused.
///
/// Read lap by lap: the laps of a collection work side by side, and the node's
/// own status and `iter` tell one of them only.
pub(super) async fn stop_sessions(
    state: &Arc<Runs>,
    run_id: &str,
    run_state: &RunState,
    nodes: &BTreeSet<&String>,
) -> bool {
    let held: Vec<(&str, i64)> = nodes
        .iter()
        .filter_map(|id| run_state.nodes.get(id.as_str()).map(|node| (id, node)))
        .flat_map(|(id, node)| {
            let laps = node.iterations.iter().filter(|l| l.status.holds_session());
            laps.map(|lap| (id.as_str(), lap.iter))
        })
        .collect();
    for &(node_id, iter) in &held {
        let stopped = node_primitives::stop_node(&node_primitives::StopNodeParams {
            run_id,
            node_id,
            iter,
        });
        for ev in &stopped.events {
            if let Err(e) = append_event(state, ev).await {
                error!("failed to append the stop of {node_id}#{iter}: {e}");
            }
        }
    }
    for &(node_id, iter) in &held {
        node_primitives::kill_stopped_session(state.runner(), run_id, node_id, iter);
    }
    !held.is_empty()
}
