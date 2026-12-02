//! Runners an extension provides (API 0.41): the seam through which the core
//! runs a Run somewhere other than inside the daemon.
//!
//! The decision side of a Run (its scheduler, its event log) stays in the
//! daemon; its execution (the sessions, the worktrees) goes through the runner
//! contract. The core implements both ends of that contract: the daemon's end,
//! and the `pdo runner` mode of the binary, which runs in another process (on
//! another machine, in a container). An extension provides what lies between
//! them:
//!
//! - in the daemon, a [`RunnerProvider`]: it answers the **Affectation** of a
//!   Run ([`Assignment`]) and opens a [`FrameLink`] to a Runner it named;
//! - in the `pdo runner` process, the outbound [`FrameLink`] of
//!   [`Extension::runner_transport`](crate::Extension::runner_transport).
//!
//! Each end hands the frames it receives to a [`FrameSink`]. The extension
//! carries [`RunnerFrame`]s and **never interprets them**: their body is the
//! core's own message, versioned by [`RunnerFrame::protocol`]. A frame that
//! does not arrive is the core's business (it resends what must arrive).
//!
//! A Runner the provider declares lost ([`Host::runner_lost`](crate::Host::runner_lost))
//! interrupts every live node of the Runs assigned to it; their relaunch asks
//! for a new Affectation.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::Actor;

/// How a provider names one of its Runners. Opaque to the core, which only
/// hands it back ([`RunnerProvider::open_link`]) and records it on the Run.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RunnerId(pub String);

impl RunnerId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for RunnerId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// One message of the runner contract, as an extension carries it: the
/// version of the contract it is written in and its body. The extension
/// transports it as is (serialize the whole struct as JSON, for instance) and
/// never reads the body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunnerFrame {
    /// The version of the runner contract the body is written in.
    pub protocol: u32,
    /// The core's message.
    pub body: serde_json::Value,
}

/// What the core asks a provider when a Run is created, or when a node of a
/// Run whose Runner was lost is relaunched.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AssignmentRequest {
    /// The Run to assign.
    pub run_id: String,
    /// The Projet the Run is in, if any.
    pub project_id: Option<String>,
    /// Who starts the Run (or relaunches its node), `None` when nobody is
    /// known (a Run older than its creator's record).
    pub actor: Option<Actor>,
    /// Whether the Run is sandboxed. A sandboxed Run always stays on the
    /// embedded Runner: the core ignores any other answer.
    pub sandboxed: bool,
    /// The Runner the Run was on, when the request is a relaunch after that
    /// Runner was lost.
    pub relaunch_of: Option<RunnerId>,
}

impl AssignmentRequest {
    pub fn new(run_id: impl Into<String>) -> Self {
        Self {
            run_id: run_id.into(),
            project_id: None,
            actor: None,
            sandboxed: false,
            relaunch_of: None,
        }
    }

    pub fn in_project(mut self, project_id: Option<String>) -> Self {
        self.project_id = project_id;
        self
    }

    pub fn by(mut self, actor: Option<Actor>) -> Self {
        self.actor = actor;
        self
    }

    pub fn sandboxed(mut self, sandboxed: bool) -> Self {
        self.sandboxed = sandboxed;
        self
    }

    pub fn relaunching(mut self, lost: Option<RunnerId>) -> Self {
        self.relaunch_of = lost;
        self
    }
}

/// Where a Run runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assignment {
    /// On the Runner embedded in the daemon, as without any extension.
    Embedded,
    /// On one of the provider's Runners.
    Runner(RunnerId),
}

/// Why a frame could not be sent: the link is down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkDown(pub String);

impl std::fmt::Display for LinkDown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "runner link down: {}", self.0)
    }
}

impl std::error::Error for LinkDown {}

/// One end of a link, as the core sends through it.
pub trait FrameLink: Send + Sync {
    /// Send one frame to the other end. Must not block for long: queue it.
    /// `Err` when the link is down; the core resends what must arrive once it
    /// is back.
    ///
    /// The core may call it from any thread, and then wait for the reply on
    /// that same thread: never from a worker of the daemon's tokio runtime,
    /// so a link whose `send` wakes a task of that runtime (a writer task fed
    /// by a channel) gets its frame written while the core waits. A caller of
    /// the core that waits for a Runner's reply from async code moves off the
    /// runtime's workers first (`spawn_blocking`).
    fn send(&self, frame: RunnerFrame) -> Result<(), LinkDown>;

    /// Close the link. Nothing by default.
    fn close(&self) {}
}

/// Where an end of a link hands what it receives: the core's.
pub trait FrameSink: Send + Sync {
    /// A frame from the other end, in the order it was sent. Hand it from a
    /// thread of the extension's own (a reader thread), never from the
    /// daemon's runtime: the core waits for some replies on that runtime's
    /// threads. The core never blocks in it.
    fn frame(&self, frame: RunnerFrame);

    /// The link closed (the other end went away). The core stops sending
    /// through it; in the daemon, it asks the provider for a new link at its
    /// next command.
    fn closed(&self, _detail: &str) {}
}

/// The Runners an extension provides, in the daemon.
pub trait RunnerProvider: Send + Sync {
    /// Where the Run of `request` runs. Called once when a Run is created
    /// (after its target and sandbox are frozen, before anything of it is
    /// executed) and once per relaunch after its Runner was lost. Keep it
    /// quick: it is on the creation's path. A panic is [`Assignment::Embedded`].
    fn assign(&self, request: &AssignmentRequest) -> Assignment;

    /// How people read `runner`: the name the core shows wherever it names
    /// it (the Run's Info, a refused creation, a node's cause). Asked with
    /// each Affectation to `runner` and recorded with it. Its id by default.
    fn runner_name(&self, runner: &RunnerId) -> String {
        runner.to_string()
    }

    /// Open a link to `runner`: frames for the Runner go through the returned
    /// [`FrameLink`], frames from it to `inbound`. Called at the first command
    /// for a Run assigned to `runner` and again after the link closed. `Err`
    /// names why the Runner cannot be reached.
    fn open_link(
        &self,
        runner: &RunnerId,
        inbound: Arc<dyn FrameSink>,
    ) -> Result<Box<dyn FrameLink>, String>;

    /// The core forgot the Affectation of `run_id` it got from
    /// [`assign`](Self::assign): the creation of the Run (or its relaunch on
    /// a new Runner) failed after it, or the core did not keep the Runner
    /// named (a sandboxed Run, a repository it cannot host, a Runner it
    /// cannot reach), and nothing of the Run runs on that Runner. Free what the provider reserved for it (a place on
    /// the Runner). Called at most once per Affectation, never for an
    /// [`Assignment::Embedded`] answer. Nothing by default.
    fn forget(&self, _run_id: &str) {}
}

/// The command line of `pdo runner`, after `runner`: what the extension reads
/// to open its outbound link (an address, a token, a file descriptor…). The
/// core reads `--root <dir>` (where the Runner clones its workspaces) and
/// `--name <name>` (how it names itself) from it too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunnerModeArgs {
    pub args: Vec<String>,
}

impl RunnerModeArgs {
    pub fn new(args: Vec<String>) -> Self {
        Self { args }
    }

    /// The value after `--<name>` (or in `--<name>=<value>`), if any.
    pub fn value(&self, name: &str) -> Option<&str> {
        let flag = format!("--{name}");
        let prefix = format!("--{name}=");
        let mut it = self.args.iter();
        while let Some(arg) = it.next() {
            if arg == &flag {
                return it.next().map(String::as_str);
            }
            if let Some(v) = arg.strip_prefix(&prefix) {
                return Some(v);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_round_trips_as_json_untouched() {
        let frame = RunnerFrame {
            protocol: 2,
            body: serde_json::json!({ "anything": [1, 2] }),
        };
        let json = serde_json::to_string(&frame).unwrap();
        assert_eq!(serde_json::from_str::<RunnerFrame>(&json).unwrap(), frame);
    }

    #[test]
    fn the_mode_args_read_both_spellings() {
        let args = RunnerModeArgs::new(vec![
            "--root".into(),
            "/r".into(),
            "--name=r1".into(),
            "--stdio".into(),
        ]);
        assert_eq!(args.value("root"), Some("/r"));
        assert_eq!(args.value("name"), Some("r1"));
        assert_eq!(args.value("absent"), None);
    }

    #[test]
    fn a_provider_naming_nothing_shows_the_runners_id() {
        struct Unnamed;
        impl RunnerProvider for Unnamed {
            fn assign(&self, _request: &AssignmentRequest) -> Assignment {
                Assignment::Embedded
            }
            fn open_link(
                &self,
                _runner: &RunnerId,
                _inbound: Arc<dyn FrameSink>,
            ) -> Result<Box<dyn FrameLink>, String> {
                Err("none".into())
            }
        }
        assert_eq!(
            Unnamed.runner_name(&RunnerId::new("8f1c-uuid")),
            "8f1c-uuid"
        );
    }

    #[test]
    fn an_assignment_request_says_what_it_relaunches() {
        let request = AssignmentRequest::new("r1")
            .sandboxed(true)
            .relaunching(Some(RunnerId::new("lost")));
        assert!(request.sandboxed);
        assert_eq!(request.relaunch_of.unwrap().as_str(), "lost");
    }
}
