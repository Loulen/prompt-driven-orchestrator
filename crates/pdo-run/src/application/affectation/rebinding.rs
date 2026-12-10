//! One change of a Run's Runner at a time (CORE-502): a relaunch that moves
//! the Run off a lost Runner, a reattach that records it back on the Runner
//! that comes back. Each reads the journal and appends under the Run's turn,
//! so neither decides on a journal the other is about to change.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::OwnedMutexGuard;

/// The turns of the Runs whose Runner is changing (`Runs::rebinding`).
#[derive(Default)]
pub(crate) struct Rebinding(Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>);

impl Rebinding {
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

    #[tokio::test]
    async fn a_run_changes_runner_one_turn_at_a_time_and_others_do_not_wait() {
        let rebinding = Arc::new(Rebinding::default());
        let held = rebinding.turn("r1").await;
        let other = tokio::time::timeout(Duration::from_millis(50), rebinding.turn("r2")).await;
        assert!(other.is_ok(), "another Run takes its turn at once");
        drop(other);
        let waiting = {
            let rebinding = rebinding.clone();
            tokio::spawn(async move { rebinding.turn("r1").await })
        };
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!waiting.is_finished(), "the same Run waits for its turn");
        drop(held);
        let next = tokio::time::timeout(Duration::from_secs(5), waiting).await;
        assert!(next.is_ok(), "the turn passes once released");
        drop(next);
        drop(rebinding.turn("r3").await);
        let turns = rebinding.0.lock().unwrap().len();
        assert!(turns <= 1, "turns no one holds are forgotten ({turns})");
    }
}
