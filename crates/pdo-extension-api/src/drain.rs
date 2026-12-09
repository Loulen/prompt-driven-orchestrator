//! The **Drain** of a provided Runner (ADR-0133), and the relaunch of a node
//! whose Runner a provider proved lost.
//!
//! A Runner drains on its provider's demand
//! ([`Host::drain_runner`](crate::Host::drain_runner)) or on its own stop
//! signal, which `pdo runner` announces to the daemon. It takes nothing new:
//! each of its Runs is set aside ([`Host::set_aside_run`](crate::Host::set_aside_run)),
//! a node at work given a delay to end its turn. A node still at work at the
//! deadline is **cut**: its Run is set aside all the same, then resumed at
//! once elsewhere by a new Affectation, without waiting for an answer, the
//! agent told that its last command may have been cut. The provider learns
//! that the Runner drains ([`RunnerProvider::runner_draining`](crate::RunnerProvider::runner_draining)),
//! then that it is drained ([`RunnerProvider::runner_drained`](crate::RunnerProvider::runner_drained)).
//! A Runner drained on its stop signal then stops; once a new process of it
//! (a new Instance) links, it takes Runs again
//! ([`RunnerProvider::runner_drain_lifted`](crate::RunnerProvider::runner_drain_lifted)).
//!
//! A provider that proves a loss (a new `pdo runner` process that stopped the
//! sessions of the previous one, [`RunnerModeArgs::inherited_sessions_stopped`](crate::RunnerModeArgs::inherited_sessions_stopped))
//! relaunches each node through [`Host::relaunch_node`](crate::Host::relaunch_node).
//! The core never calls it itself (ADR-0049).

use std::future::Future;
use std::pin::Pin;
use std::time::{Duration, SystemTime};

use crate::{RunnerId, SetAsideRefusal};

/// The delay a Drain gives a node at work to end its turn, when its caller
/// names none: the one a Runner announces on its stop signal by default.
pub const DRAIN_TURN_DELAY: Duration = Duration::from_secs(60);

/// What [`Host::drain_runner`](crate::Host::drain_runner) asks.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DrainRequest {
    pub runner: RunnerId,
    /// How long a node at work may take to end its turn before it is cut
    /// (cut to [`SET_ASIDE_MAX_TURN_DELAY`](crate::SET_ASIDE_MAX_TURN_DELAY)).
    pub turn_delay: Duration,
}

impl DrainRequest {
    /// A Drain of `runner` with [`DRAIN_TURN_DELAY`].
    pub fn new(runner: RunnerId) -> Self {
        Self {
            runner,
            turn_delay: DRAIN_TURN_DELAY,
        }
    }

    pub fn with_turn_delay(mut self, delay: Duration) -> Self {
        self.turn_delay = delay;
        self
    }
}

/// Who asked a Runner to drain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DrainCause {
    /// The Runner's own stop signal (its service stopped, its machine going
    /// away): it stops once drained.
    Signal,
    /// Its provider ([`Host::drain_runner`](crate::Host::drain_runner)): the
    /// Runner stays up.
    Asked,
}

/// What [`RunnerProvider::runner_draining`](crate::RunnerProvider::runner_draining)
/// says: why the Runner drains, and until when a node at work may end its
/// turn there.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RunnerDrain {
    pub cause: DrainCause,
    /// When a node still at work is cut.
    pub deadline: SystemTime,
    /// The Runs on the Runner when it started to drain.
    pub runs: Vec<String>,
}

impl RunnerDrain {
    pub fn new(cause: DrainCause, deadline: SystemTime, runs: Vec<String>) -> Self {
        Self {
            cause,
            deadline,
            runs,
        }
    }
}

/// How a Drain went: the answer of [`Host::drain_runner`](crate::Host::drain_runner)
/// and what [`RunnerProvider::runner_drained`](crate::RunnerProvider::runner_drained)
/// says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct DrainReport {
    /// The Runs set aside, waiting for a person (or for a Runner to resume).
    pub set_aside: Vec<String>,
    /// The Runs whose node at work was cut at the deadline: set aside, then
    /// resumed at once elsewhere (or waiting for a Runner to resume).
    pub cut: Vec<String>,
    /// The Runs between two nodes: their next node launches at once on the
    /// Runner a new Affectation names, from the work of the last one.
    pub moved: Vec<String>,
    /// The Runs that ended meanwhile: nothing left to set aside.
    pub ended: Vec<String>,
    /// The Runs that stay on the Runner, with why (a node that cannot resume
    /// its conversation…): they end with it.
    pub stayed: Vec<(String, SetAsideRefusal)>,
}

impl DrainReport {
    /// Whether every Run left the Runner (or ended).
    pub fn drained(&self) -> bool {
        self.stayed.is_empty()
    }
}

/// Why the core did not drain a Runner (the daemon is starting or stopping,
/// no extension provides Runners).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DrainRefusal {
    pub reason: String,
}

impl DrainRefusal {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }
}

impl std::fmt::Display for DrainRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason)
    }
}

/// The answer of [`Host::drain_runner`](crate::Host::drain_runner): the
/// report once every Run left the Runner, or stayed.
pub type DrainingRunner = Pin<Box<dyn Future<Output = Result<DrainReport, DrainRefusal>> + Send>>;

/// The answer of a host that drains nothing.
pub(crate) fn not_drained() -> DrainingRunner {
    Box::pin(std::future::ready(Err(DrainRefusal::new(
        "this host drains no Runner",
    ))))
}

/// The node was not interrupted by its Runner's loss: nothing to relaunch.
pub const RELAUNCH_NOT_INTERRUPTED: &str = "node_not_interrupted";
/// No such Run, or no such node in it.
pub const RELAUNCH_NOT_FOUND: &str = "node_not_found";
/// The relaunch was refused (no Runner has a place, the Run cannot move…).
pub const RELAUNCH_REFUSED: &str = "relaunch_refused";

/// What [`Host::relaunch_node`](crate::Host::relaunch_node) asks: relaunch
/// a node its provider proved lost with its Runner, saying why.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct NodeRelaunch {
    pub run_id: String,
    pub node_id: String,
    /// Why, as a person reads it in the Run's journal (« its Runner restarted
    /// and stopped the previous sessions »).
    pub reason: String,
}

impl NodeRelaunch {
    pub fn new(
        run_id: impl Into<String>,
        node_id: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            run_id: run_id.into(),
            node_id: node_id.into(),
            reason: reason.into(),
        }
    }
}

/// How a relaunched node starts again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RelaunchMechanism {
    /// Its conversation resumes from its Point de reprise, on the Runner its
    /// new Affectation names.
    Resumed,
    /// It starts again (its harness does not resume, the daemon does not hold
    /// its conversation).
    Restarted,
}

/// The answer of [`Host::relaunch_node`](crate::Host::relaunch_node):
/// how the node starts again, or why it does not (a stable code among the
/// `RELAUNCH_*` constants, and its reason).
pub type NodeRelaunching =
    Pin<Box<dyn Future<Output = Result<RelaunchMechanism, SetAsideRefusal>> + Send>>;

/// The answer of a host that relaunches nothing.
pub(crate) fn not_relaunched() -> NodeRelaunching {
    Box::pin(std::future::ready(Err(SetAsideRefusal::new(
        RELAUNCH_REFUSED,
        "this host relaunches no node",
    ))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drain_gives_a_minute_to_end_a_turn_by_default() {
        let request = DrainRequest::new(RunnerId::new("r1"));
        assert_eq!(request.turn_delay, Duration::from_secs(60));
        let shorter = request.with_turn_delay(Duration::from_secs(5));
        assert_eq!(shorter.turn_delay, Duration::from_secs(5));
    }

    #[test]
    fn a_report_is_drained_once_no_run_stays() {
        let mut report = DrainReport::default();
        assert!(report.drained());
        report
            .stayed
            .push(("r".into(), SetAsideRefusal::new("node_cannot_resume", "no")));
        assert!(!report.drained());
    }

    #[tokio::test]
    async fn the_neutral_answers_drain_and_relaunch_nothing() {
        assert!(not_drained().await.is_err());
        assert_eq!(not_relaunched().await.unwrap_err().code, RELAUNCH_REFUSED);
    }
}
