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

    /// Whether this Tentative comes after the one a session of the same node
    /// runs, at iteration `iter`, attempt `attempt` (ADR-0050 §2): a later
    /// iteration, or a later attempt of the same one. A session that carries
    /// no attempt (launched before sessions carried it) is the first attempt
    /// that could be: superseded by any Tentative of its iteration or a later
    /// one. Another node, or another Run, is never superseded.
    pub fn supersedes(&self, iter: i64, attempt: Option<u32>) -> bool {
        (self.iter, self.attempt) > (iter, attempt.unwrap_or(0))
    }

    /// [`Self::supersedes`] for a Tentative `other` of the same node of the
    /// same Run; another node or another Run is never superseded.
    pub fn supersedes_key(&self, other: &AttemptKey) -> bool {
        self.run_id == other.run_id
            && self.node_id == other.node_id
            && self.supersedes(other.iter, Some(other.attempt))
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

    #[test]
    fn a_tentative_supersedes_every_earlier_one_of_its_node_and_no_later_one() {
        let key = AttemptKey::new("r", "n", 2, 2);
        // An earlier attempt of the iteration, any attempt of an earlier one.
        assert!(key.supersedes(2, Some(1)));
        assert!(key.supersedes(1, Some(5)));
        // Itself, a later attempt, a later iteration.
        assert!(!key.supersedes(2, Some(2)));
        assert!(!key.supersedes(2, Some(3)));
        assert!(!key.supersedes(3, Some(1)));
        // No attempt carried: earlier, unless of a later iteration.
        assert!(key.supersedes(2, None));
        assert!(key.supersedes(1, None));
        assert!(!key.supersedes(3, None));
        // Of another node, or another Run: never.
        assert!(key.supersedes_key(&AttemptKey::new("r", "n", 1, 1)));
        assert!(!key.supersedes_key(&AttemptKey::new("r", "m", 1, 1)));
        assert!(!key.supersedes_key(&AttemptKey::new("q", "n", 1, 1)));
    }
}
