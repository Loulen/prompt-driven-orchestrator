//! The reset of a Run by a Retry, seen by what advances the Run as one step.
//!
//! A Retry resets its node and what follows it, opens the next laps, then
//! starts the node: several events. Whatever advances the Run (a completion's
//! tail, an edit of its pipeline, a command) and read the log between two of
//! them launched what the Retry was resetting: a node on the lap just stopped,
//! or the retried node at its old lap. The Retry was refused, or the loop
//! stayed stuck. One lock per Run keeps them apart: advances go together, a
//! Retry goes alone.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use tokio::sync::{OwnedRwLockReadGuard, OwnedRwLockWriteGuard, RwLock};

use crate::domain::event::{Event, EventKind};
use crate::Runs;

/// One lock per Run (being reset or advanced, its secrets changed, or its
/// manager started), forgotten once nobody holds it.
#[derive(Default)]
pub(crate) struct RunLocks(Mutex<HashMap<String, Weak<RwLock<()>>>>);

impl RunLocks {
    pub(crate) fn of(&self, run_id: &str) -> Arc<RwLock<()>> {
        let mut locks = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(lock) = locks.get(run_id).and_then(Weak::upgrade) {
            return lock;
        }
        locks.retain(|_, lock| lock.strong_count() > 0);
        let lock = Arc::new(RwLock::new(()));
        locks.insert(run_id.to_string(), Arc::downgrade(&lock));
        lock
    }
}

/// Neither guard is ever taken twice by one task: a reset that waits holds
/// back the next advance.
impl Runs {
    /// Open the reset of `run_id`: until the guard drops, nothing else
    /// advances it. Taken before the Retry reads the log, held to its launch;
    /// a gesture that takes skips back holds it from its read to its re-open.
    pub async fn begin_reset(&self, run_id: &str) -> OwnedRwLockWriteGuard<()> {
        self.resets.of(run_id).write_owned().await
    }

    /// Advance `run_id` outside any reset: held from the read of its log to
    /// the last launch decided on that read.
    pub(crate) async fn begin_advance(&self, run_id: &str) -> OwnedRwLockReadGuard<()> {
        self.resets.of(run_id).read_owned().await
    }

    /// Hold `run_id` still: `None` while something advances or resets it, whose
    /// next event may be long to come.
    pub(crate) fn hold_still(&self, run_id: &str) -> Option<OwnedRwLockWriteGuard<()>> {
        self.resets.of(run_id).try_write_owned().ok()
    }
}

/// Whether a reset came after the last completion of `node_id`: its edges are
/// then the next run's to fire.
pub(crate) fn reset_since_completion(events: &[Event], node_id: &str) -> bool {
    let last = |kind: EventKind| {
        events
            .iter()
            .rposition(|e| e.kind == kind && e.node_id.as_deref() == Some(node_id))
    };
    last(EventKind::NodeInvalidated) > last(EventKind::NodeCompleted)
}
