//! A node whose session was resumed with nobody's answer still waits for one
//! (ADR-0133, CORE-563): the start of its session lifted its wait, which is
//! declared again. So is one that a dialog of its harness covered.

use pdo_runner::AttemptKey;
use tracing::warn;

use crate::application::events::{append_event, load_events};
use crate::application::node::late_launch::moved_on;
use crate::domain::declared_wait::declared_again;
use crate::domain::event::{Event, EventKind};
use crate::domain::projection;
use crate::domain::state::{AwaitingInfo, NodeStatus};
use crate::Runs;

impl Runs {
    /// Declare again the `wait` of the node that Tentative `key` resumed, as it
    /// was before (`None`: a wait nothing more is known of). Not one that moved
    /// on (CORE-690) or completed while its session launched.
    pub(crate) async fn waits_again(&self, key: &AttemptKey, wait: Option<&AwaitingInfo>) {
        if let Ok(events) = load_events(self, &key.run_id).await {
            let gone = projection::project(&events).is_some_and(|run| {
                let node = run.nodes.get(&key.node_id);
                let lap = node.and_then(|node| node.lap_status(key.iter));
                moved_on(&events, &run, key) || lap.is_some_and(NodeStatus::is_settled_complete)
            });
            if gone {
                return;
            }
        }
        let payload = match wait {
            Some(wait) => declared_again(wait),
            None => serde_json::json!({ "cause": "declared" }),
        };
        let event = Event {
            id: None,
            run_id: key.run_id.clone(),
            ts: pdo_kernel::clock::now_iso(),
            kind: EventKind::NodeAwaitingUser,
            node_id: Some(key.node_id.clone()),
            iter: Some(key.iter),
            payload: Some(payload),
        };
        if let Err(e) = append_event(self, &event).await {
            warn!("{key}: not waiting again: {e:#}");
        }
    }
}
