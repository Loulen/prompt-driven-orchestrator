//! One sending at a time per Run (CORE-703): a sending numbers its comments
//! after those of the log and starts the manager if it is not running. Two at
//! once would take the same ids, and the message of one would reach no one.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::OwnedMutexGuard;

/// The turns of the Runs whose comments are being sent, or sent again.
#[derive(Default)]
pub(crate) struct SendingTurns(Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>);

impl SendingTurns {
    /// Wait for `run_id`'s turn, held until the guard drops. A turn no one
    /// holds nor waits for is forgotten.
    pub(crate) async fn turn(&self, run_id: &str) -> OwnedMutexGuard<()> {
        let turn = {
            let mut turns = self.0.lock().unwrap_or_else(|e| e.into_inner());
            turns.retain(|_, t| Arc::strong_count(t) > 1);
            turns.entry(run_id.to_string()).or_default().clone()
        };
        turn.lock_owned().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test(start_paused = true)]
    async fn a_run_sends_one_batch_at_a_time_and_other_runs_do_not_wait() {
        let turns = SendingTurns::default();
        let soon = Duration::from_millis(50);
        let held = turns.turn("r1").await;
        assert!(tokio::time::timeout(soon, turns.turn("r2")).await.is_ok());
        assert!(tokio::time::timeout(soon, turns.turn("r1")).await.is_err());
        drop(held);
        assert!(tokio::time::timeout(soon, turns.turn("r1")).await.is_ok());
        drop(turns.turn("r3").await);
        assert_eq!(turns.0.lock().unwrap().len(), 1, "the others are forgotten");
    }
}
