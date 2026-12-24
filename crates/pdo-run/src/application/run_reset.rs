//! The reset of a Run by a Retry, seen by the ticks as one step.
//!
//! A Retry resets its node and what follows it, opens the next laps, then
//! starts the node: several events. A tick that read the log between two of
//! them (the pipeline watcher's, a completion's) took the reset node for one
//! never started, and started it at lap 1, or a loop member at its old lap: the
//! Retry was refused, or the loop stayed stuck.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use tokio::sync::{OwnedRwLockWriteGuard, RwLock};

use crate::application::events::load_events;
use crate::domain::event::Event;
use crate::Runs;

/// One lock per Run (being reset or read, or its secrets changed), forgotten
/// once nobody holds it.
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

impl Runs {
    /// Open the reset of `run_id`: until the guard drops, no tick reads its log.
    /// Never run a tick of this Run while holding it.
    pub async fn begin_reset(&self, run_id: &str) -> OwnedRwLockWriteGuard<()> {
        self.resets.of(run_id).write_owned().await
    }

    /// The log of `run_id` for a tick, outside any reset. The lock is held for
    /// the read alone, never while the tick launches a node.
    pub(crate) async fn load_events_for_tick(&self, run_id: &str) -> anyhow::Result<Vec<Event>> {
        let lock = self.resets.of(run_id);
        let _no_reset = lock.read().await;
        load_events(self, run_id).await
    }
}
