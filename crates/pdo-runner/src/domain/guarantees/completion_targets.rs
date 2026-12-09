//! Which Tentative a `pdo complete` relayed by a Runner completes.
//!
//! The call names its Run, its node and its iteration (`PDO_NODE_ITER`): the
//! laps of a collection region run side by side, each completes its own
//! iteration, never the lap launched last. Within an iteration, the newest
//! attempt is the one that runs (ADR-0050 §2).

use std::collections::HashMap;

use crate::domain::contract::{AttemptKey, Iterations};

/// The Tentatives launched on a Runner that a completion may name.
#[derive(Debug, Default)]
pub struct CompletionTargets {
    by_iteration: HashMap<(String, String, i64), AttemptKey>,
}

/// What a launch replaced: given back by [`CompletionTargets::undo`] when the
/// launch creates nothing.
#[derive(Debug)]
#[must_use]
pub struct Replaced(Vec<AttemptKey>);

impl CompletionTargets {
    /// `key` is launched: a completion of its iteration completes it, and no
    /// longer a Tentative it supersedes ([`AttemptKey::supersedes_key`]).
    pub fn launch(&mut self, key: &AttemptKey, iterations: Iterations) -> Replaced {
        let superseded: Vec<_> = self
            .by_iteration
            .iter()
            .filter(|(_, k)| key.supersedes_key(k, iterations))
            .map(|(slot, _)| slot.clone())
            .collect();
        let mut replaced: Vec<_> = superseded
            .into_iter()
            .filter_map(|slot| self.by_iteration.remove(&slot))
            .collect();
        // Launched again (a resume of the same Tentative): what the slot held
        // comes back if this launch creates nothing.
        replaced.extend(self.by_iteration.insert(slot_of(key), key.clone()));
        Replaced(replaced)
    }

    /// The launch of `key` created nothing: the node goes back to the
    /// Tentatives it had.
    pub fn undo(&mut self, key: &AttemptKey, replaced: Replaced) {
        if self.by_iteration.get(&slot_of(key)) == Some(key) {
            self.by_iteration.remove(&slot_of(key));
        }
        for previous in replaced.0 {
            self.by_iteration
                .entry(slot_of(&previous))
                .or_insert(previous);
        }
    }

    /// The Tentative a completion of `run_id`/`node_id` completes: the one of
    /// iteration `iter`, or, for a call that names none (an older CLI), the
    /// one of the highest iteration and attempt. `None`: no Tentative of it was launched here.
    pub fn target(&self, run_id: &str, node_id: &str, iter: Option<i64>) -> Option<AttemptKey> {
        match iter {
            Some(iter) => self
                .by_iteration
                .get(&(run_id.to_string(), node_id.to_string(), iter))
                .cloned(),
            None => self
                .by_iteration
                .values()
                .filter(|k| k.run_id == run_id && k.node_id == node_id)
                .max()
                .cloned(),
        }
    }
}

fn slot_of(key: &AttemptKey) -> (String, String, i64) {
    (key.run_id.clone(), key.node_id.clone(), key.iter)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: Iterations = Iterations::SideBySide;
    const SEQ: Iterations = Iterations::InSequence;

    fn key(iter: i64, attempt: u32) -> AttemptKey {
        AttemptKey::new("r", "n", iter, attempt)
    }

    #[test]
    fn each_lap_of_a_collection_completes_its_own_iteration() {
        let mut targets = CompletionTargets::default();
        let _ = targets.launch(&key(1, 1), SIDE);
        let _ = targets.launch(&key(2, 1), SIDE);
        assert_eq!(targets.target("r", "n", Some(1)), Some(key(1, 1)));
        assert_eq!(targets.target("r", "n", Some(2)), Some(key(2, 1)));
    }

    #[test]
    fn a_retry_completes_its_newest_attempt() {
        let mut targets = CompletionTargets::default();
        let _ = targets.launch(&key(1, 1), SEQ);
        let _ = targets.launch(&key(1, 2), SEQ);
        assert_eq!(targets.target("r", "n", Some(1)), Some(key(1, 2)));
    }

    #[test]
    fn a_later_iteration_in_sequence_forgets_the_earlier_ones() {
        let mut targets = CompletionTargets::default();
        let _ = targets.launch(&key(1, 1), SEQ);
        let _ = targets.launch(&key(2, 1), SEQ);
        assert_eq!(targets.target("r", "n", Some(1)), None);
        assert_eq!(targets.target("r", "n", Some(2)), Some(key(2, 1)));
    }

    #[test]
    fn a_call_without_iteration_completes_the_newest_tentative_of_its_node() {
        let mut targets = CompletionTargets::default();
        let _ = targets.launch(&key(2, 1), SIDE);
        let _ = targets.launch(&key(1, 3), SIDE);
        let _ = targets.launch(&AttemptKey::new("r", "m", 9, 1), SIDE);
        assert_eq!(targets.target("r", "n", None), Some(key(2, 1)));
        assert_eq!(targets.target("q", "n", None), None);
    }

    #[test]
    fn a_failed_second_launch_of_the_same_tentative_keeps_it() {
        let mut targets = CompletionTargets::default();
        let _ = targets.launch(&key(1, 1), SEQ);
        let replaced = targets.launch(&key(1, 1), SEQ);
        targets.undo(&key(1, 1), replaced);
        assert_eq!(targets.target("r", "n", Some(1)), Some(key(1, 1)));
    }

    #[test]
    fn a_launch_that_creates_nothing_gives_the_node_back() {
        let mut targets = CompletionTargets::default();
        let _ = targets.launch(&key(1, 1), SEQ);
        let replaced = targets.launch(&key(2, 1), SEQ);
        targets.undo(&key(2, 1), replaced);
        assert_eq!(targets.target("r", "n", Some(1)), Some(key(1, 1)));
        assert_eq!(targets.target("r", "n", Some(2)), None);
    }
}
