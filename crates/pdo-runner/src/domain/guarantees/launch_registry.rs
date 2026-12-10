//! The Runner's side of « never two launches of one Tentative ».

use std::collections::HashSet;

use crate::domain::contract::{AttemptKey, Iterations};

/// The answer to a launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    /// The Tentative is the caller's to launch.
    Claimed,
    /// A launch already holds it: the caller launches nothing.
    AlreadyLaunched,
}

/// The Tentatives a Runner launched and has not released.
#[derive(Debug, Default)]
pub struct LaunchRegistry {
    held: HashSet<AttemptKey>,
}

impl LaunchRegistry {
    /// Claim `key` for a launch.
    pub fn claim(&mut self, key: &AttemptKey) -> Claim {
        if self.held.insert(key.clone()) {
            Claim::Claimed
        } else {
            Claim::AlreadyLaunched
        }
    }

    /// Give `key` back: its launch failed before anything ran, so a retry of
    /// the same Tentative is legitimate.
    pub fn release(&mut self, key: &AttemptKey) {
        self.held.remove(key);
    }

    /// Give back every attempt of one iteration: its session was reaped or
    /// killed, nothing of it runs any more.
    pub fn release_iteration(&mut self, run_id: &str, node_id: &str, iter: i64) {
        self.held
            .retain(|k| !(k.run_id == run_id && k.node_id == node_id && k.iter == iter));
    }

    /// Give back every Tentative of `key`'s node that `key` supersedes
    /// ([`AttemptKey::supersedes_key`]): their sessions were stopped by its
    /// launch.
    pub fn release_superseded(&mut self, key: &AttemptKey, iterations: Iterations) {
        self.held.retain(|k| !key.supersedes_key(k, iterations));
    }

    /// Forget every Tentative of a Run (archived, forgotten).
    pub fn forget_run(&mut self, run_id: &str) {
        self.held.retain(|k| k.run_id != run_id);
    }

    pub fn holds(&self, key: &AttemptKey) -> bool {
        self.held.contains(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_launch_of_one_tentative_is_refused() {
        let mut registry = LaunchRegistry::default();
        let key = AttemptKey::new("r", "n", 1, 1);
        assert_eq!(registry.claim(&key), Claim::Claimed);
        assert_eq!(registry.claim(&key), Claim::AlreadyLaunched);
    }

    #[test]
    fn a_launch_gives_back_the_tentatives_it_supersedes_and_only_those() {
        let mut registry = LaunchRegistry::default();
        let keys = [
            AttemptKey::new("r", "n", 1, 1),
            AttemptKey::new("r", "n", 2, 1),
            AttemptKey::new("r", "n", 2, 3),
            AttemptKey::new("r", "m", 1, 1),
            AttemptKey::new("q", "n", 1, 1),
        ];
        for key in &keys {
            registry.claim(key);
        }
        registry.release_superseded(&AttemptKey::new("r", "n", 2, 2), Iterations::InSequence);
        let held: Vec<bool> = keys.iter().map(|k| registry.holds(k)).collect();
        assert_eq!(held, [false, false, true, true, true]);
    }

    #[test]
    fn a_new_attempt_of_the_same_iteration_is_its_own_tentative() {
        let mut registry = LaunchRegistry::default();
        assert_eq!(
            registry.claim(&AttemptKey::new("r", "n", 1, 1)),
            Claim::Claimed
        );
        assert_eq!(
            registry.claim(&AttemptKey::new("r", "n", 1, 2)),
            Claim::Claimed
        );
    }

    #[test]
    fn a_released_tentative_may_be_launched_again() {
        let mut registry = LaunchRegistry::default();
        let key = AttemptKey::new("r", "n", 1, 1);
        registry.claim(&key);
        registry.release(&key);
        assert_eq!(registry.claim(&key), Claim::Claimed);
        registry.forget_run("r");
        assert!(!registry.holds(&key));
    }

    #[test]
    fn a_reaped_iteration_holds_no_claim() {
        let mut registry = LaunchRegistry::default();
        registry.claim(&AttemptKey::new("r", "n", 1, 1));
        registry.claim(&AttemptKey::new("r", "n", 1, 2));
        registry.claim(&AttemptKey::new("r", "n", 2, 1));
        registry.release_iteration("r", "n", 1);
        assert!(!registry.holds(&AttemptKey::new("r", "n", 1, 2)));
        assert!(registry.holds(&AttemptKey::new("r", "n", 2, 1)));
    }
}
