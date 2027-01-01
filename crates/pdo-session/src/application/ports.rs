//! What the session use cases need from the outside world.
//!
//! [`Tmux`] is the single path through which PDO touches tmux: the legacy
//! crate, the PTY bridge and the shared terminal all go through it. The other
//! ports are the Run facts the session context reads without owning them —
//! implemented by the `run` side, which depends on this crate, never the
//! reverse.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;

use pdo_kernel::{Operation, Place, ResourceKind, Verb};

use crate::domain::declared_wait::WaitFacts;
use crate::domain::launch::ContainerExec;
use crate::domain::pane::{PaneTarget, ReattachOutcome};
use crate::domain::reaper::{NodeRunInfo, SweepTtls};
use crate::domain::set_aside::SetAsideResume;

/// A future a port returns: boxed, so the ports stay object-safe behind an
/// `Arc<dyn …>` (ADR-0079, D23).
mod inputs;
mod tmux;
pub use inputs::{NoInputProfiles, NodeInputs};
pub use tmux::{PaneExit, Tmux};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// An OS terminal window attached to a session (`POST /sessions/{id}/attach`).
pub trait TerminalWindow: Send + Sync {
    /// Open one running `attach` (a shell command line), and name the terminal
    /// program that was used.
    fn open(&self, session: &str, attach: &str) -> anyhow::Result<String>;
}

/// Keystrokes for a remote terminal; `false` once its attach is gone.
pub type TerminalInput = Box<dyn Fn(&[u8]) -> bool + Send + Sync>;

/// A terminal of a session that runs elsewhere than on this daemon's tmux (a
/// node of a Run on a Runner in another process, CORE-388): the PTY bridge
/// pipes its socket through it instead of attaching a local `tmux attach`.
pub struct RemoteTerminal {
    /// What the session's terminal writes; closed when the attach ends on
    /// the other side.
    pub output: tokio::sync::mpsc::Receiver<Vec<u8>>,
    /// Keystrokes for the session.
    pub input: TerminalInput,
    /// The browser's terminal changed size.
    pub resize: Box<dyn Fn(u16, u16) + Send + Sync>,
    /// The browser left: detach.
    pub close: Box<dyn Fn() + Send + Sync>,
}

/// Where the terminals of the sessions running elsewhere are opened, and which
/// sessions are still in launch (the runner context, CORE-388).
pub trait RemoteTerminals: Send + Sync {
    /// The terminal of `session` at `cols` × `rows`, `None` when it runs on
    /// this daemon's tmux (the bridge attaches it locally).
    fn open(&self, session: &str, cols: u16, rows: u16) -> Option<RemoteTerminal>;

    /// Whether `session` is *en lancement*: it may not exist yet, and an
    /// attach now would end at once.
    fn in_launch(&self, session: &str) -> bool;
}

/// Why a Run could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunLookup {
    /// No such Run.
    NotFound,
    /// Its log could not be read.
    Storage(String),
}

/// The Run facts behind a declared wait (#588, ADR-0069). Implemented by the
/// `run` side.
pub trait NodeWaits: Send + Sync {
    /// What the Run's projection says about `(run, node)`; `Err` when the log
    /// could not be read.
    fn wait_facts<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
    ) -> BoxFuture<'a, Result<Option<WaitFacts>, String>>;

    /// Whether the agent of `(run, node, iter)` has **background work** still
    /// open, by its transcript (CORE-496, ADR-0113 §1): its turn end then
    /// declares no wait. `false` when nothing can be read.
    fn background_work_open<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
    ) -> BoxFuture<'a, bool>;

    /// Append `NodeAwaitingUser` with `payload` (`{cause, message?}`).
    fn record_awaiting<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
        payload: serde_json::Value,
    ) -> BoxFuture<'a, Result<(), String>>;

    /// Append `NodeResumed` with `payload` (`{source}`).
    fn record_resumed<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
        payload: serde_json::Value,
    ) -> BoxFuture<'a, Result<(), String>>;

    /// Append the event of `gesture` on the node's terminal, with `payload`
    /// (`{source, actor}`).
    fn record_terminal_gesture<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
        gesture: TerminalGesture,
        payload: serde_json::Value,
    ) -> BoxFuture<'a, Result<(), String>>;

    /// When `(run, node)` waits set aside (ADR-0133), at `iter` when given:
    /// keep `text` from `source` on behalf of `actor` and ask for the Run's
    /// Reprise. `Ok(None)` when the node is not set aside (at that iteration).
    fn resume_set_aside<'a>(
        &'a self,
        actor: &'a pdo_kernel::Actor,
        run_id: &'a str,
        node_id: &'a str,
        iter: Option<i64>,
        text: &'a str,
        source: &'a str,
    ) -> BoxFuture<'a, Result<Option<SetAsideResume>, String>> {
        let _ = (actor, run_id, node_id, iter, text, source);
        Box::pin(std::future::ready(Ok(None)))
    }

    /// The Run's turn (ADR-0133): held from the check of a live session to
    /// the paste, no Mise de côté stops that session in between. Never held
    /// while [`NodeWaits::resume_set_aside`] runs.
    fn hold_turn<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Box<dyn Send + 'static>> {
        let _ = run_id;
        Box::pin(std::future::ready(Box::new(()) as Box<dyn Send>))
    }
}

/// What an Actor did on a node's terminal that the Run's log keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalGesture {
    /// It took the hand: the pilot of the terminal changed to it.
    TakenOver,
    /// It took the floor: its first input after a take-over or a wait.
    Typed,
}

/// The Run facts behind a node's pane, and the in-place re-attach of its
/// session (ADR-0049 §3a). Implemented by the `run` side.
pub trait NodePanes: Send + Sync {
    /// Where `(run, node, iter)` stands, or `Ok(None)` when the node is not in
    /// the Run.
    fn pane_target<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
    ) -> BoxFuture<'a, Result<Option<PaneTarget>, RunLookup>>;

    /// Resume the node's agent session in place.
    fn reattach<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
        session: &'a str,
    ) -> BoxFuture<'a, ReattachOutcome>;
}

/// A terminal Run a shell may be opened in (ADR-0021).
pub struct ShellTarget {
    /// Terminal, not archived, worktree still on disk.
    pub eligible: bool,
    /// The Run's pipeline worktree.
    pub worktree: PathBuf,
    /// The `docker exec` of the Run's shell session into its container, `None`
    /// when the Run is not sandboxed.
    pub sandbox: Option<Box<dyn ContainerExec>>,
}

impl ShellTarget {
    /// Where the shell opens.
    pub fn place(&self) -> Place {
        match self.sandbox {
            Some(_) => Place::Container,
            None => Place::Machine,
        }
    }
}

/// The Runs a shell opens in. Implemented by the `run` side.
pub trait RunShells: Send + Sync {
    fn shell_target<'a>(&'a self, run_id: &'a str)
        -> BoxFuture<'a, Result<ShellTarget, RunLookup>>;

    /// Make sure the Run's container is up: a host reboot leaves it stopped, and
    /// a sandboxed Run's shell must never fall back to a host bash.
    fn ensure_sandbox_ready<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Result<(), String>>;
}

/// The owners of the live sessions, as the orphan sweep reads them (ADR-0038).
/// Implemented by the `run` side.
pub trait SessionOwners: Send + Sync {
    /// Each `(run_id, node_id)` owner's facts, in order; `None` for an owner
    /// absent from the log. `Err` aborts the sweep before it kills anything.
    fn owners<'a>(
        &'a self,
        owners: &'a [(String, String)],
    ) -> BoxFuture<'a, Result<Vec<Option<NodeRunInfo>>, String>>;

    /// The sweep's TTLs, `stored → env → default`, read fresh at every pass.
    fn ttls(&self) -> BoxFuture<'_, SweepTtls>;
}

/// The daemon-wide gauges of the status bar (`GET /sessions`).
pub trait DaemonGauges: Send + Sync {
    /// Live node sessions, daemon-wide.
    fn live_sessions(&self) -> BoxFuture<'_, usize>;
    /// The configured session cap.
    fn session_cap(&self) -> BoxFuture<'_, usize>;
    /// The persistent-service health, observed at boot.
    fn service_health(&self) -> serde_json::Value;
    /// The Capacité a provider of Runners gives; `None` without one.
    fn runner_capacity(&self) -> Option<pdo_extension_api::RunnerCapacity> {
        None
    }
}

/// The Projets of a Run (CORE-3): an Operation on a Run's node, session or
/// shell is in them. Implemented by the `run` side.
pub trait RunProjects: Send + Sync {
    /// The Projets `run_id` is in; none for an unknown Run.
    fn projects_of_run<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Vec<String>>;

    /// Where the shell of `run_id` runs: in the Run's container, or on the
    /// machine. `None` for an unknown Run, and by default.
    fn shell_place_of_run<'a>(&'a self, _run_id: &'a str) -> BoxFuture<'a, Option<Place>> {
        Box::pin(async { None })
    }

    /// `verb` on the Session hébergée `session`, as its record (never its
    /// name) has it asked; on that name, in no Projet, by default and for a
    /// session not recorded.
    fn operation_on_hosted(&self, session: &str, verb: Verb) -> Operation {
        Operation::new(ResourceKind::Session, verb).on(session)
    }

    /// The Garde de pilotage of the Session hébergée `session`, from its
    /// record: the Operation its extension asked the core to check before
    /// any gesture that drives its terminal. None by default, for a session
    /// opened without one and for a session not recorded.
    fn pilot_guard_of_hosted(&self, _session: &str) -> Option<pdo_kernel::Operation> {
        None
    }
}

/// What a node iteration's transcript says of its latest native question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestionLookup {
    /// PDO reads no transcript for it (no agent, a harness with no reader).
    NoTranscript,
    /// Read with the `harness` that wrote it; `last` is `None` when no native
    /// question was ever asked.
    Read {
        harness: String,
        last: Option<pdo_harness::transcript::LastQuestion>,
    },
}

/// The native questions of a node's transcript (CORE-366), implemented by
/// the `run` side, which locates the transcript.
pub trait NodeQuestions: Send + Sync {
    fn last_question<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        iter: i64,
    ) -> BoxFuture<'a, Result<QuestionLookup, String>>;
}

/// No transcript is read: a use case's until it is given the run side's.
pub struct NoQuestions;

impl NodeQuestions for NoQuestions {
    fn last_question<'a>(
        &'a self,
        _run_id: &'a str,
        _node_id: &'a str,
        _iter: i64,
    ) -> BoxFuture<'a, Result<QuestionLookup, String>> {
        Box::pin(async { Ok(QuestionLookup::NoTranscript) })
    }
}

/// No Run is in any Projet: a use case's Projets until it is given its own.
pub struct NoRunProjects;

impl RunProjects for NoRunProjects {
    fn projects_of_run<'a>(&'a self, _run_id: &'a str) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async { Vec::new() })
    }
}

/// The Projets of the session `session`: those of the Run it belongs to (a
/// node's, a manager's, a run shell's), the one a Session hébergée is
/// recorded in; none for an Agent de support or a name PDO does not give.
pub async fn projects_of_session(projects: &dyn RunProjects, session: &str) -> Vec<String> {
    use crate::domain::names::{is_hosted_session, parse_session_name};
    match parse_session_name(session) {
        Some(_) if is_hosted_session(session) => {
            projects.operation_on_hosted(session, Verb::Read).projects
        }
        Some(parsed) => match parsed.run_id() {
            Some(run_id) => projects.projects_of_run(run_id).await,
            None => Vec::new(),
        },
        None => Vec::new(),
    }
}

/// `verb` on the session `session`, in its Projets, saying where its terminal
/// runs when it is a run shell.
pub async fn operation_on_session(
    projects: &dyn RunProjects,
    session: &str,
    verb: Verb,
) -> Operation {
    use crate::domain::names::{is_hosted_session, parse_session_name, ParsedSession};
    if is_hosted_session(session) {
        return projects.operation_on_hosted(session, verb);
    }
    let operation = Operation::new(ResourceKind::Session, verb)
        .on(session)
        .in_projects(projects_of_session(projects, session).await);
    let place = match parse_session_name(session) {
        Some(ParsedSession::Shell { run_id }) => projects.shell_place_of_run(&run_id).await,
        _ => None,
    };
    match place {
        Some(place) => operation.in_place(place),
        None => operation,
    }
}

/// The Garde de pilotage of the session `session`: the one a Session
/// hébergée is recorded with; none for a Run's session, an Agent de support
/// or a name PDO does not give.
pub fn pilot_guard_of_session(
    projects: &dyn RunProjects,
    session: &str,
) -> Option<pdo_kernel::Operation> {
    crate::domain::names::is_hosted_session(session)
        .then(|| projects.pilot_guard_of_hosted(session))
        .flatten()
}
