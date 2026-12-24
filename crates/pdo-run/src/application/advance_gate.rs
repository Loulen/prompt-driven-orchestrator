//! A Retry resets a Run in several writes (its downstream, the node itself,
//! the next lap of a loop, the launch). Whatever advances the Run (a
//! completion's tail, an edit of its pipeline, a command) and read the log
//! between two of them launched what the Retry was resetting: a node on the
//! lap just stopped, or the retried node before the Retry did. The gate keeps
//! them apart, Run by Run: advances go together, a Retry goes alone.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use tokio::sync::{OwnedRwLockReadGuard, OwnedRwLockWriteGuard, RwLock};

use crate::domain::event::{Event, EventKind};

/// Never taken twice by one task: a Retry that waits holds back the next advance.
#[derive(Default)]
pub struct AdvanceGate(Mutex<HashMap<String, Weak<RwLock<()>>>>);

impl AdvanceGate {
    /// Held while something other than a Retry advances `run_id`.
    pub async fn advancing(&self, run_id: &str) -> OwnedRwLockReadGuard<()> {
        self.of(run_id).read_owned().await
    }

    /// Held by a Retry from its read of `run_id`'s log to its launch.
    pub async fn resetting(&self, run_id: &str) -> OwnedRwLockWriteGuard<()> {
        self.of(run_id).write_owned().await
    }

    fn of(&self, run_id: &str) -> Arc<RwLock<()>> {
        let mut gates = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(gate) = gates.get(run_id).and_then(Weak::upgrade) {
            return gate;
        }
        gates.retain(|_, gate| gate.strong_count() > 0);
        let gate = Arc::new(RwLock::new(()));
        gates.insert(run_id.to_string(), Arc::downgrade(&gate));
        gate
    }
}

/// Whether a reset came after the last completion of `node_id`: its edges are
/// then the next run's to fire.
pub fn reset_since_completion(events: &[Event], node_id: &str) -> bool {
    let last = |kind: EventKind| {
        events
            .iter()
            .rposition(|e| e.kind == kind && e.node_id.as_deref() == Some(node_id))
    };
    last(EventKind::NodeInvalidated) > last(EventKind::NodeCompleted)
}
