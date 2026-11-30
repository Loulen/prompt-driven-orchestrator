//! The Tentative: one launch of one iteration of a node.

use serde::{Deserialize, Serialize};

/// What names one Tentative everywhere in the contract: `(Run, node, iter,
/// attempt)`. A restart of the same iteration opens a new attempt; a reattach
/// of its session keeps it. A node end is deduplicated on it, and a launch is
/// refused when one already holds it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AttemptKey {
    pub run_id: String,
    pub node_id: String,
    pub iter: i64,
    /// From 1. An event log written before attempts were recorded reads 1.
    pub attempt: u32,
}

impl AttemptKey {
    pub fn new(run_id: &str, node_id: &str, iter: i64, attempt: u32) -> Self {
        Self {
            run_id: run_id.to_string(),
            node_id: node_id.to_string(),
            iter,
            attempt,
        }
    }

    /// Whether `other` names the same iteration, whatever its attempt.
    pub fn same_iteration(&self, other: &AttemptKey) -> bool {
        self.run_id == other.run_id && self.node_id == other.node_id && self.iter == other.iter
    }
}

impl std::fmt::Display for AttemptKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}/{}#{}.{}",
            self.run_id, self.node_id, self.iter, self.attempt
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_attempts_of_one_iteration_share_it_but_differ() {
        let a = AttemptKey::new("r", "n", 2, 1);
        let b = AttemptKey::new("r", "n", 2, 2);
        assert!(a.same_iteration(&b));
        assert_ne!(a, b);
        assert_eq!(b.to_string(), "r/n#2.2");
    }
}
