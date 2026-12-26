//! The sessions a Retry ends: those of every node it resets. The reset takes a
//! node off the projection, laps included, so a session left at work would run
//! on unseen in the tree the retried node starts again in.

use std::sync::Arc;

use tracing::error;

use crate::application::events::append_event;
use crate::application::node::primitives as node_primitives;
use crate::application::retry_reset::HeldSession;
use crate::Runs;

/// Stop each of `sessions`. All are recorded before the first one is killed
/// (CORE-526): on a provided Runner a kill may wait, and nothing must read the
/// next ones as dead or done meanwhile. A late `pdo complete` is then refused.
pub(super) async fn stop_sessions(state: &Arc<Runs>, run_id: &str, sessions: &[HeldSession]) {
    for HeldSession { node_id, iter } in sessions {
        let stopped = node_primitives::stop_node(&node_primitives::StopNodeParams {
            run_id,
            node_id,
            iter: *iter,
            reason: node_primitives::STOPPED_BY_USER,
        });
        for ev in &stopped.events {
            if let Err(e) = append_event(state, ev).await {
                error!("failed to append the stop of {node_id}#{iter}: {e}");
            }
        }
    }
    for HeldSession { node_id, iter } in sessions {
        node_primitives::kill_stopped_session(state.runner(), run_id, node_id, *iter);
    }
}
