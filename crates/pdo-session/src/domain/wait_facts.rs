//! What the Run's projection says of a node for a wait: its iterations, and what
//! each of them waits for.

use super::declared_wait::CAUSE_DECLARED;
use super::proposed_answers::ProposedAnswers;

/// The wait a node currently shows, as the projection folded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwaitingMarker {
    pub cause: String,
    pub message: Option<String>,
    /// The answers the wait proposes (CORE-367); empty for most waits.
    pub proposed: ProposedAnswers,
}

/// One iteration of the node, as far as a wait cares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IterationFacts {
    pub iter: i64,
    /// `Running` or `AwaitingUser`: the iteration holds a session.
    pub holds_session: bool,
    /// The iteration runs `interactive: true`: a human talks to its agent.
    pub interactive: bool,
    /// The wait of an item of a collection, its own beside its siblings'.
    pub wait: Option<AwaitingMarker>,
}

/// A started node's facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeWaitFacts {
    /// The iteration it speaks for: its latest, or the item of a collection
    /// that asks.
    pub iter: i64,
    /// Its status is `AwaitingUser`.
    pub awaiting: bool,
    /// The wait it shows, when the projection kept one.
    pub marker: Option<AwaitingMarker>,
    pub iterations: Vec<IterationFacts>,
}

impl NodeWaitFacts {
    /// Whether iteration `iter` waits, and the wait it shows: its own, or the
    /// node's when it speaks for that iteration.
    pub(super) fn wait_of(&self, iter: i64) -> (bool, Option<&AwaitingMarker>) {
        let mut attempts = self.iterations.iter();
        let own = attempts.find(|a| a.iter == iter && a.wait.is_some());
        match own {
            Some(attempt) => (true, attempt.wait.as_ref()),
            None if self.iter == iter && self.awaiting => (true, self.marker.as_ref()),
            None => (false, None),
        }
    }

    /// Whether iteration `iter` waits for a cause `which` accepts. A wait with
    /// no marker counts as declared.
    pub(super) fn waits_for(&self, iter: i64, which: &[&str]) -> bool {
        let (awaiting, marker) = self.wait_of(iter);
        awaiting && which.contains(&marker.map_or(CAUSE_DECLARED, |m| m.cause.as_str()))
    }
}

/// What the Run's projection says about one node, for a wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitFacts {
    /// The Run is live (running, awaiting, paused).
    pub run_live: bool,
    /// The pipeline defines the node.
    pub defined: bool,
    /// The node is a `script` node.
    pub is_script: bool,
    /// `None` while the node never started.
    pub node: Option<NodeWaitFacts>,
}
