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
//!   since API 0.46 it may also have the Run **wait** for a place
//!   ([`Assignment::Wait`]) or **refuse** it ([`Assignment::Refused`]),
//!   knowing the harness the Run runs on ([`AssignmentRequest::harness`])
//!   and, since API 0.47, every harness its nodes can launch
//!   ([`AssignmentRequest::harnesses`]), since API 0.51 with the nodes that
//!   run on each harness but the Run's ([`AssignmentRequest::harness_nodes`]);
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
//!
//! A **Run en attente** (API 0.46) is created (its journal, its branch, its
//! mirror worktree) but nothing of it starts: no node, no Pipeline Manager.
//! When the provider signals that a place may have freed
//! ([`Host::runner_place_freed`](crate::Host::runner_place_freed)), the core
//! asks again for the Affectation of the waiting Runs, oldest first, up to the
//! first one that still waits. A provider that never answers `Wait` nor
//! `Refused` behaves as before.
//!
//! A Runner **drains** (ADR-0133, [`DrainRequest`](crate::DrainRequest)) on its stop signal or
//! when its provider asks ([`Host::drain_runner`](crate::Host::drain_runner)):
//! its Runs are set aside, a node at work cut at the deadline and resumed
//! elsewhere; the provider hears it ([`RunnerProvider::runner_draining`],
//! [`RunnerProvider::runner_drained`]).

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{Actor, AssignmentRefusal, NodeModel, PipelineNode};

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
    /// Who starts the Run, `None` when nobody is known (a Run older than its
    /// creator's record). A relaunch ([`relaunch_of`](Self::relaunch_of)) and
    /// a Reprise ([`previous_runner`](Self::previous_runner)) are asked as the
    /// Run's creator, whoever relaunches it.
    pub actor: Option<Actor>,
    /// Whether the Run is sandboxed. A sandboxed Run always stays on the
    /// embedded Runner: the core ignores any other answer, but a refusal that
    /// says it holds for it ([`AssignmentRefusal::sandboxed_too`]).
    pub sandboxed: bool,
    /// Whether the embedded Runner does not take this Run: an extension
    /// imposes the Sandbox there
    /// ([`Host::impose_sandbox`](crate::Host::impose_sandbox)) and this Run
    /// stays out of one (its creation chose `off`, or it already ran without
    /// one on a provided Runner). Name a Runner, or answer
    /// [`Assignment::Wait`]; [`Assignment::Embedded`] makes it wait too.
    pub embedded_excluded: bool,
    /// The Runner the Run was on, when the request is a relaunch after that
    /// Runner was lost: a provider may give it back when it is there again,
    /// before any other. Whichever Runner it names, the embedded one
    /// included, the node resumes its conversation from the daemon's mirror.
    pub relaunch_of: Option<RunnerId>,
    /// The Runner the Run was on before it was set aside, when the request
    /// is its **Reprise** (ADR-0133): a provider may prefer it when it has a
    /// place. A Reprise that waits ([`Assignment::Wait`]) is asked again
    /// ahead of the new Runs.
    pub previous_runner: Option<RunnerId>,
    /// Whether the Run already waits for a place (API 0.46): the core asks
    /// again after [`Host::runner_place_freed`](crate::Host::runner_place_freed)
    /// or a restart of the daemon.
    pub waiting: bool,
    /// The harness the Run runs on (API 0.46): the one its Agent names, an
    /// inherited choice resolved as its nodes resolve it (the Projet, the
    /// default of whoever starts it, the instance). A node pinned to another
    /// harness runs on that one: [`Self::harnesses`] names them all. Set by
    /// the core on every request; `None` only from a request built without
    /// it.
    pub harness: Option<String>,
    /// Every harness the Run's nodes can launch (API 0.47): [`Self::harness`]
    /// first, then each other one a node of its pipeline resolves to (its
    /// own Agent, the harness it pins), once each, in name order. A Runner
    /// that lacks one of them would interrupt that node at its launch. The
    /// Pipeline Manager, started on demand, resolves its own. Set by the
    /// core on every request; empty only from a request built without it.
    pub harnesses: Vec<String>,
    /// For each harness of [`Self::harnesses`] but [`Self::harness`], the
    /// agent nodes of its pipeline that run on it (API 0.51), in the order
    /// the pipeline lists them: the nodes to name when a Runner lacks that
    /// harness. Set by the core on every request; empty only from a request
    /// built without it, or for a Run whose nodes all run on its harness.
    pub harness_nodes: BTreeMap<String, Vec<PipelineNode>>,
    /// The harness and the model of every agent node of its pipeline (API
    /// 0.53), in the order the pipeline lists them, the nodes on the Run's
    /// own harness included. Set by the core on every request; empty only
    /// from a request built without it, or for a pipeline without agent
    /// node.
    pub node_models: Vec<NodeModel>,
}

impl AssignmentRequest {
    pub fn new(run_id: impl Into<String>) -> Self {
        Self {
            run_id: run_id.into(),
            project_id: None,
            actor: None,
            sandboxed: false,
            embedded_excluded: false,
            relaunch_of: None,
            previous_runner: None,
            waiting: false,
            harness: None,
            harnesses: Vec::new(),
            harness_nodes: BTreeMap::new(),
            node_models: Vec::new(),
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

    /// Whether the embedded Runner does not take the Run
    /// ([`Self::embedded_excluded`]).
    pub fn excluding_embedded(mut self, excluded: bool) -> Self {
        self.embedded_excluded = excluded;
        self
    }

    pub fn relaunching(mut self, lost: Option<RunnerId>) -> Self {
        self.relaunch_of = lost;
        self
    }

    /// The Reprise of a Run set aside from `previous` ([`Self::previous_runner`]).
    pub fn resuming(mut self, previous: Option<RunnerId>) -> Self {
        self.previous_runner = previous;
        self
    }

    pub fn waiting(mut self, waiting: bool) -> Self {
        self.waiting = waiting;
        self
    }

    pub fn on_harness(mut self, harness: impl Into<String>) -> Self {
        self.harness = Some(harness.into());
        self
    }

    /// Every harness the Run's nodes can launch ([`Self::harnesses`]).
    pub fn launching(mut self, harnesses: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.harnesses = harnesses.into_iter().map(Into::into).collect();
        self
    }

    /// The nodes that run on each harness but the Run's
    /// ([`Self::harness_nodes`]).
    pub fn with_harness_nodes(mut self, nodes: BTreeMap<String, Vec<PipelineNode>>) -> Self {
        self.harness_nodes = nodes;
        self
    }

    /// The harness and model of each agent node ([`Self::node_models`]).
    pub fn with_node_models(mut self, node_models: Vec<NodeModel>) -> Self {
        self.node_models = node_models;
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
    /// Nowhere yet (API 0.46): every Runner that could carry the Run is full
    /// or away. At its creation, the Run is created and waits; its
    /// Affectation is asked again, in order of creation, after
    /// [`Host::runner_place_freed`](crate::Host::runner_place_freed). The
    /// provider reserves nothing for it. A new Run is asked at its creation
    /// whatever waits: to keep the order of creation, answer `Wait` to new
    /// Runs while some still wait. Ignored for a sandboxed Run, which
    /// stays on the embedded Runner, and on a relaunch after a loss, which
    /// is refused for now (the node can be relaunched again later).
    Wait,
    /// Nowhere, ever (API 0.46): no Runner can carry the Run. At its
    /// creation, the Run is not created: the caller gets the refusal (`409`,
    /// its reason and its remedy). A waiting Run refused later fails with
    /// that reason. Ignored for a sandboxed Run, unless the refusal says it
    /// holds for it ([`AssignmentRefusal::sandboxed_too`]).
    Refused(AssignmentRefusal),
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
    ///
    /// The core never sends a frame larger than 16 MiB once serialized as
    /// JSON (a WebSocket transport's default frame limit): a transport
    /// carries at least that much.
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
    /// executed), once per relaunch after its Runner was lost, once per
    /// Reprise of a Run set aside ([`AssignmentRequest::previous_runner`]),
    /// and again for a Run that waits ([`AssignmentRequest::waiting`]) each time the core
    /// walks the waiting Runs. Asked again, as at the creation, when the daemon
    /// stopped before it recorded the answer and the Run's first Node had not
    /// started. Keep it quick: it is on the creation's path.
    /// A panic is [`Assignment::Embedded`].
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
    /// cannot reach), and nothing of the Run runs on that Runner; or the Run
    /// was set aside (ADR-0133): its sessions stopped, it gives its place
    /// back until its Reprise asks [`assign`](Self::assign) again. Free what
    /// the provider reserved for it (a place on the Runner). Called at most
    /// once per Affectation, never for an [`Assignment::Embedded`] answer.
    /// Nothing by default.
    fn forget(&self, _run_id: &str) {}

    /// Why `run_id`, which waits for a place ([`Assignment::Wait`]), waits,
    /// as `reader` reads it (`None`: nobody known): the core shows it where
    /// the Run was created (`POST /runs`, `pdo run create`), under its place
    /// in line. Asked once the Run is created and waits. Keep it quick: it is
    /// on the creation's path. `None` by default: the Run waits for a place,
    /// nothing more to say.
    fn wait_reason(&self, _run_id: &str, _reader: Option<&Actor>) -> Option<crate::WaitReason> {
        None
    }

    /// `runner` drains (ADR-0133): on its own stop signal, or because the
    /// provider asked ([`Host::drain_runner`](crate::Host::drain_runner)).
    /// Its Runs are being set aside; a node at work is cut at
    /// [`RunnerDrain::deadline`](crate::RunnerDrain::deadline). Until it is
    /// drained, the core places no Run there (an Affectation to it waits).
    /// Called once per Drain, before any Run leaves. Nothing by default.
    fn runner_draining(&self, _runner: &RunnerId, _drain: &crate::RunnerDrain) {}

    /// `runner` is drained (ADR-0133): every Run left it, or stays with its
    /// reason ([`DrainReport::stayed`](crate::DrainReport::stayed)). One
    /// drained on its stop signal stops now. Nothing by default.
    fn runner_drained(&self, _runner: &RunnerId, _report: &crate::DrainReport) {}

    /// The Drain of `runner` on its stop signal is lifted (ADR-0133): you
    /// named it in an Affectation and a new process of it (a new Instance)
    /// answered, so the core places Runs there again and asks the waiting
    /// Runs again. A Drain you asked
    /// ([`Host::drain_runner`](crate::Host::drain_runner)) is never lifted by
    /// a link: whether the Runner takes Runs after it stays your decision.
    /// Nothing by default.
    fn runner_drain_lifted(&self, _runner: &RunnerId) {}

    /// The Capacité of its Runners ([`RunnerCapacity`](crate::RunnerCapacity)): the status bar
    /// shows it instead of the sessions of the daemon's machine. Read with every `GET /sessions`
    /// (a page's poll, a Run's event): keep it quick, from memory. Signal a change with
    /// [`Host::runner_capacity_changed`](crate::Host::runner_capacity_changed). `None` by default
    /// (and on a panic): the status bar shows the sessions.
    fn capacity(&self) -> Option<crate::RunnerCapacity> {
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
    fn a_refusal_carries_its_code_its_reason_and_its_remedy() {
        let refusal = AssignmentRefusal::new("no_runner", "nobody carries it")
            .with_remedy("install it on a Runner");
        assert_eq!(refusal.code, "no_runner");
        assert_eq!(refusal.reason, "nobody carries it");
        assert_eq!(refusal.remedy.as_deref(), Some("install it on a Runner"));
        assert!(AssignmentRequest::new("r").waiting(true).waiting);
    }

    #[test]
    fn an_assignment_request_says_what_it_relaunches() {
        let request = AssignmentRequest::new("r1")
            .sandboxed(true)
            .relaunching(Some(RunnerId::new("lost")));
        assert!(request.sandboxed);
        assert_eq!(request.relaunch_of.unwrap().as_str(), "lost");
    }

    #[test]
    fn an_assignment_request_names_every_harness_the_run_launches() {
        assert!(AssignmentRequest::new("r1").harnesses.is_empty());
        let request = AssignmentRequest::new("r1")
            .on_harness("claude")
            .launching(["claude", "opencode"]);
        assert_eq!(request.harness.as_deref(), Some("claude"));
        assert_eq!(request.harnesses, ["claude", "opencode"]);
        assert!(request.harness_nodes.is_empty());
    }

    #[test]
    fn an_assignment_request_names_the_nodes_of_each_other_harness() {
        let nodes = BTreeMap::from([(
            "opencode".to_string(),
            vec![
                PipelineNode::new("review").named("Reviewer"),
                PipelineNode::new("fix"),
            ],
        )]);
        let request = AssignmentRequest::new("r1")
            .on_harness("claude")
            .launching(["claude", "opencode"])
            .with_harness_nodes(nodes);
        let labels: Vec<&str> = request.harness_nodes["opencode"]
            .iter()
            .map(PipelineNode::label)
            .collect();
        assert_eq!(labels, ["Reviewer", "fix"]);
        assert_eq!(
            serde_json::to_value(&request.harness_nodes["opencode"]).unwrap(),
            serde_json::json!([{ "id": "review", "name": "Reviewer" }, { "id": "fix" }])
        );
    }
}
