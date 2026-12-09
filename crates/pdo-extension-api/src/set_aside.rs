//! The **Mise de côté** of a Run (ADR-0133): what a Runner provider asks
//! through [`Host::set_aside_run`](crate::Host::set_aside_run), and why the
//! core refuses it.
//!
//! A Run set aside keeps its state (its Point de reprise, its conversations
//! in the daemon's mirror) but not its place: its sessions (its nodes', its
//! Pipeline Manager's) stop, its Affectation is given back
//! ([`RunnerProvider::forget`](crate::RunnerProvider::forget)), and its nodes
//! still wait for a person (`awaiting_user`, marked `set_aside`). An answer
//! to one of them, a « Resume », or a message to its Pipeline Manager asks
//! for its **Reprise**: the core asks for its Affectation again, naming the
//! Runner it left ([`AssignmentRequest::previous_runner`](crate::AssignmentRequest::previous_runner)),
//! and its sessions resume their conversations there.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

/// The Run is already set aside.
pub const SET_ASIDE_ALREADY: &str = "already_set_aside";
/// The Run is not live, or not yet on a Runner (ended, paused, waiting for a
/// Runner, being prepared).
pub const SET_ASIDE_NOT_LIVE: &str = "not_live";
/// The Run is sandboxed: it stays on the embedded Runner.
pub const SET_ASIDE_SANDBOXED: &str = "sandboxed";
/// The Run is on the embedded Runner: it holds no place a provider counts.
pub const SET_ASIDE_EMBEDDED: &str = "embedded_runner";
/// A live node's harness cannot resume its conversation by its identity (or
/// it is a `script` node).
pub const SET_ASIDE_CANNOT_RESUME: &str = "node_cannot_resume";
/// A live node's conversation is not in the daemon's mirror.
pub const SET_ASIDE_NO_CONVERSATION: &str = "conversation_missing";
/// A node is at work and no delay was granted to end its turn.
pub const SET_ASIDE_NODE_WORKING: &str = "node_working";
/// A node was still at work when the delay granted to end its turn ran out.
pub const SET_ASIDE_TURN_NOT_ENDED: &str = "turn_not_ended";
/// No such Run.
pub const SET_ASIDE_RUN_NOT_FOUND: &str = "run_not_found";
/// The longest delay granted to a node at work to end its turn: a longer one
/// is cut to it.
pub const SET_ASIDE_MAX_TURN_DELAY: Duration = Duration::from_secs(30 * 60);
/// The Run could not be set aside (its Point de reprise was not pushed, the
/// daemon is stopping…).
pub const SET_ASIDE_FAILED: &str = "set_aside_failed";

/// Why a Run was not set aside: a stable code (one of the `SET_ASIDE_*`
/// constants) a program branches on, and the reason a person reads, naming
/// the node that holds it back when there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SetAsideRefusal {
    pub code: String,
    pub reason: String,
    /// The node that holds the Run back, when one does.
    pub node_id: Option<String>,
}

impl SetAsideRefusal {
    pub fn new(code: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            reason: reason.into(),
            node_id: None,
        }
    }

    pub fn on_node(mut self, node_id: impl Into<String>) -> Self {
        self.node_id = Some(node_id.into());
        self
    }
}

impl std::fmt::Display for SetAsideRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.reason, self.code)
    }
}

/// What [`Host::set_aside_run`](crate::Host::set_aside_run) asks.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SetAsideRequest {
    pub run_id: String,
    /// How long a node at work may take to end its turn before the Run is
    /// set aside (`None`: a node at work refuses at once,
    /// [`SET_ASIDE_NODE_WORKING`]).
    pub turn_delay: Option<Duration>,
}

impl SetAsideRequest {
    pub fn new(run_id: impl Into<String>) -> Self {
        Self {
            run_id: run_id.into(),
            turn_delay: None,
        }
    }

    pub fn with_turn_delay(mut self, delay: Option<Duration>) -> Self {
        self.turn_delay = delay;
        self
    }
}

/// The answer of [`Host::set_aside_run`](crate::Host::set_aside_run): `Ok`
/// once the Run is set aside.
pub type SettingAside = Pin<Box<dyn Future<Output = Result<(), SetAsideRefusal>> + Send>>;

/// The answer of a host that sets nothing aside.
pub(crate) fn not_set_aside() -> SettingAside {
    Box::pin(std::future::ready(Err(SetAsideRefusal::new(
        SET_ASIDE_FAILED,
        "this host sets no Run aside",
    ))))
}
