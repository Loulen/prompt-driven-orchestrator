//! The Tentative: one launch of one iteration of a node.

use serde::{Deserialize, Serialize};

/// How the iterations of a node follow one another, for the launch of one of
/// its Tentatives (ADR-0050 §2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Iterations {
    /// One after another: at most one is live, so a Tentative supersedes every
    /// Tentative of an earlier iteration of its node.
    InSequence,
    /// Side by side, the laps of a collection region, each live at once; or
    /// not said, by a decision side older than the field. A Tentative then
    /// supersedes only the earlier attempts of its own iteration.
    #[default]
    SideBySide,
}

impl Iterations {
    /// Whether a Tentative of iteration `mine` is compared with one of
    /// iteration `theirs`.
    fn compares(self, mine: i64, theirs: i64) -> bool {
        self == Iterations::InSequence || mine == theirs
    }
}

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
    /// attempt of the same iteration or, when the node's [`Iterations`] follow
    /// one another, any attempt of an earlier one. A session that carries no
    /// attempt (launched before sessions carried it) is the first attempt
    /// that could be. Another node, or another Run, is never superseded.
    pub fn supersedes(&self, iter: i64, attempt: Option<u32>, iterations: Iterations) -> bool {
        iterations.compares(self.iter, iter)
            && (self.iter, self.attempt) > (iter, attempt.unwrap_or(0))
    }

    /// Whether a session of the same node running iteration `iter`, attempt
    /// `attempt`, runs a **later** Tentative than this one: a launch of this
    /// one is then late. A session that carries no attempt is never later.
    pub fn superseded_by(&self, iter: i64, attempt: Option<u32>, iterations: Iterations) -> bool {
        attempt.is_some_and(|a| {
            iterations.compares(self.iter, iter) && (iter, a) > (self.iter, self.attempt)
        })
    }

    /// [`Self::supersedes`] for a Tentative `other` of the same node of the
    /// same Run; another node or another Run is never superseded.
    pub fn supersedes_key(&self, other: &AttemptKey, iterations: Iterations) -> bool {
        self.run_id == other.run_id
            && self.node_id == other.node_id
            && self.supersedes(other.iter, Some(other.attempt), iterations)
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
        let seq = Iterations::InSequence;
        // An earlier attempt of the iteration, any attempt of an earlier one.
        assert!(key.supersedes(2, Some(1), seq));
        assert!(key.supersedes(1, Some(5), seq));
        // Itself, a later attempt, a later iteration.
        assert!(!key.supersedes(2, Some(2), seq));
        assert!(!key.supersedes(2, Some(3), seq));
        assert!(!key.supersedes(3, Some(1), seq));
        // No attempt carried: earlier, unless of a later iteration.
        assert!(key.supersedes(2, None, seq));
        assert!(key.supersedes(1, None, seq));
        assert!(!key.supersedes(3, None, seq));
        // Of another node, or another Run: never.
        assert!(key.supersedes_key(&AttemptKey::new("r", "n", 1, 1), seq));
        assert!(!key.supersedes_key(&AttemptKey::new("r", "m", 1, 1), seq));
        assert!(!key.supersedes_key(&AttemptKey::new("q", "n", 1, 1), seq));
    }

    #[test]
    fn a_later_tentative_makes_a_launch_late_and_a_session_without_attempt_never_does() {
        let key = AttemptKey::new("r", "n", 2, 2);
        let seq = Iterations::InSequence;
        assert!(key.superseded_by(2, Some(3), seq));
        assert!(key.superseded_by(3, Some(1), seq));
        assert!(!key.superseded_by(2, Some(2), seq));
        assert!(!key.superseded_by(1, Some(9), seq));
        assert!(!key.superseded_by(3, None, seq));
    }

    #[test]
    fn a_lap_side_by_side_only_supersedes_earlier_attempts_of_its_own_iteration() {
        let key = AttemptKey::new("r", "n", 2, 2);
        let side = Iterations::SideBySide;
        assert!(key.supersedes(2, Some(1), side));
        assert!(key.supersedes(2, None, side));
        // Another lap, earlier or later, live at the same time: neither
        // superseded nor later.
        assert!(!key.supersedes(1, Some(1), side));
        assert!(!key.supersedes(1, None, side));
        assert!(!key.superseded_by(3, Some(1), side));
        assert!(!key.superseded_by(1, Some(5), side));
        assert!(key.superseded_by(2, Some(3), side));
        assert!(!key.supersedes_key(&AttemptKey::new("r", "n", 1, 1), side));
    }

    #[test]
    fn a_decision_side_that_says_nothing_runs_its_iterations_side_by_side() {
        assert_eq!(Iterations::default(), Iterations::SideBySide);
    }
}
