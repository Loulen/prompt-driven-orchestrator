//! A fake Runner end answering the wire in process.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo_extension_api::{
    Assignment, AssignmentRequest, FrameLink, FrameSink, LinkDown, RunnerFrame, RunnerId,
    RunnerProvider,
};

use super::super::{RemoteTimeouts, RemoteWiring};
use crate::adapters::embedded::testing::{runner, FakeTmux};
use crate::application::registry::Declaration;
use crate::application::relay::{AgentApi, DaemonCredentials, NetworkGit};
use crate::application::transport::Discard;
use crate::application::{BoxFuture, Runner, RunnerConnector, RunnerRegistry};
use crate::domain::contract::wire::MAX_FRAME_BYTES;
use crate::domain::contract::wire::{from_frame, to_frame};
use crate::domain::contract::{
    AgentCall, AgentReply, AttemptKey, DeclaredSession, FromRunner, NodeCommand, NodeTail,
    PurgeReport, Reply, RunPrepared, RunnerEvent, RunnerRequest, Sequenced, SessionOp, ToRunner,
    Welcome, PROTOCOL_VERSION,
};

/// What the fake Runner received, and the sink it answers through.
#[derive(Default)]
pub(super) struct FakeEnd {
    pub(super) requests: Mutex<Vec<RunnerRequest>>,
    pub(super) others: Mutex<Vec<ToRunner>>,
    pub(super) inbound: Mutex<Option<Arc<dyn FrameSink>>>,
    pub(super) reachable: Mutex<bool>,
    pub(super) assign_to: Mutex<Option<String>>,
    pub(super) panics: Mutex<bool>,
    /// An answer that wins over `assign_to` (a wait, a refusal).
    pub(super) answer: Mutex<Option<Assignment>>,
    /// The Runs the core told the provider to forget.
    pub(super) forgotten: Mutex<Vec<String>>,
    /// The link hands every frame to a tokio task that answers it, as a
    /// provider with a writer task does.
    pub(super) through_tokio: Mutex<bool>,
    /// The version the fake Runner settles on (this build's newest unless a
    /// test sets an older one).
    pub(super) protocol: Mutex<Option<u32>>,
    /// The version each frame from the daemon said.
    pub(super) stamps: Mutex<Vec<u32>>,
    /// The protocol revision the fake Runner says it speaks.
    pub(super) revision: Mutex<u32>,
    /// The Instance the fake Runner's Welcome says (ADR-0133).
    pub(super) instance: Mutex<Option<String>>,
    /// The Runners the core told the provider their Drain is lifted.
    pub(super) lifted: Mutex<Vec<RunnerId>>,
    /// The fake Runner answers every `Seed` with an error.
    pub(super) refuse_seed: Mutex<bool>,
    /// The sessions the fake Runner declares in its `Welcome` (CORE-502).
    pub(super) declares: Mutex<Vec<DeclaredSession>>,
    /// The fake Runner takes this many `Seed`s, then refuses the next ones.
    pub(super) seeds_before_refusal: Mutex<Option<usize>>,
    /// The largest frame the link carries: past it, the link breaks, as a
    /// WebSocket transport's does (CORE-504).
    pub(super) frame_limit: Mutex<Option<u64>>,
    /// How many times a frame too large broke the link.
    pub(super) broken: Mutex<u32>,
    /// The transcripts the Fin de nœud of a delivery carries.
    pub(super) ended_transcripts: Mutex<Vec<crate::domain::contract::FileBlob>>,
    /// What the fake Runner answers a `CloneState` with.
    pub(super) clone_state: Mutex<crate::domain::contract::CloneState>,
    /// The link drops every frame of the daemon, open as it stays.
    pub(super) drops: Mutex<bool>,
    /// The versions of the harnesses the fake Runner's `Welcome` declares.
    pub(super) harnesses: Mutex<Option<crate::domain::contract::HarnessVersions>>,
    /// Versions it sends by event before its `Welcome` (a probe just ended).
    pub(super) declares_on_hello: Mutex<Option<crate::domain::contract::HarnessVersions>>,
    /// The fake Runner answers every `Secrets` with an error.
    pub(super) refuse_secrets: Mutex<bool>,
    /// What the fake Runner sends just before it answers the stop of a
    /// session (CORE-727).
    pub(super) before_stop_reply: Mutex<Option<FromRunner>>,
}

impl FakeEnd {
    fn new() -> Arc<Self> {
        let end = Arc::new(Self::default());
        *end.reachable.lock().unwrap() = true;
        *end.assign_to.lock().unwrap() = Some("r1".into());
        *end.frame_limit.lock().unwrap() = Some(MAX_FRAME_BYTES);
        end
    }

    fn answer(&self, request: &RunnerRequest) -> Reply {
        match request {
            RunnerRequest::Hello(_) => Reply::ok(Welcome {
                protocol: self.protocol.lock().unwrap().unwrap_or(PROTOCOL_VERSION),
                runner: "fake".into(),
                revision: *self.revision.lock().unwrap(),
                inherited_sessions_stopped: None,
                instance: self.instance.lock().unwrap().clone(),
                sessions: self.declares.lock().unwrap().clone(),
                harnesses: self.harnesses.lock().unwrap().clone(),
            }),
            RunnerRequest::Seed { .. } if *self.refuse_seed.lock().unwrap() => {
                Reply::err("disk full")
            }
            RunnerRequest::Seed { .. } if self.seeds_taken_up() => Reply::err("disk full"),
            RunnerRequest::PurgeCaches { run_id } => Reply::ok(PurgeReport {
                bytes_freed: 42,
                purged: vec![PathBuf::from("/runner").join(run_id).join("target")],
                errors: vec![],
            }),
            RunnerRequest::CloneState { .. } => Reply::ok(self.clone_state.lock().unwrap().clone()),
            RunnerRequest::PrepareRun(p) => Reply::ok(RunPrepared {
                workspace_root: PathBuf::from("/runner").join(&p.run_id),
                ..Default::default()
            }),
            RunnerRequest::LaunchNode(c) => Reply::ok(Sequenced {
                seq: 1,
                event: RunnerEvent::NodeLaunched {
                    key: c.key.clone(),
                    base_sha: None,
                },
            }),
            RunnerRequest::DeliverNode(d) => Reply::ok(Sequenced {
                seq: 2,
                event: RunnerEvent::NodeEnded(crate::domain::contract::NodeEnded {
                    key: d.key.clone(),
                    outcome: crate::domain::contract::NodeOutcome::Completed,
                    delivery: crate::domain::contract::Delivery::NotDelivered,
                    outputs: vec![],
                    commit: None,
                    transcript_refs: vec![],
                    files: vec![],
                    transcripts: self.ended_transcripts.lock().unwrap().clone(),
                }),
            }),
            RunnerRequest::Inventory { candidates } => Reply::ok(
                candidates
                    .iter()
                    .map(|(k, _)| crate::domain::contract::LiveAttempt {
                        key: k.clone(),
                        session_alive: false,
                    })
                    .collect::<Vec<_>>(),
            ),
            RunnerRequest::Secrets { op, .. } => super::secrets::answer(self, op),
            _ => Reply::ok(()),
        }
    }

    /// Whether the fake Runner took all the `Seed`s it takes.
    fn seeds_taken_up(&self) -> bool {
        let Some(max) = *self.seeds_before_refusal.lock().unwrap() else {
            return false;
        };
        let taken = self
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|r| matches!(r, RunnerRequest::Seed { .. }))
            .count();
        taken >= max
    }

    /// The fake Runner goes away: the link closes.
    pub(super) fn close_link(&self) {
        self.close_link_because("the fake Runner went away");
    }

    fn close_link_because(&self, detail: &str) {
        let inbound = self.inbound.lock().unwrap().clone().unwrap();
        inbound.closed(detail);
    }

    pub(super) fn send_from_runner(&self, message: FromRunner) {
        let inbound = self.inbound.lock().unwrap().clone().unwrap();
        inbound.frame(to_frame(&message));
    }
}

pub(super) struct FakeLink(Arc<FakeEnd>);

impl FrameLink for FakeLink {
    fn send(&self, frame: RunnerFrame) -> Result<(), LinkDown> {
        if *self.0.drops.lock().unwrap() {
            return Ok(());
        }
        self.0.stamps.lock().unwrap().push(frame.protocol);
        let limit = *self.0.frame_limit.lock().unwrap();
        if let Some(limit) = limit {
            let len = serde_json::to_vec(&frame).unwrap().len() as u64;
            if len > limit {
                // The frame is lost and the whole link goes down with it.
                *self.0.broken.lock().unwrap() += 1;
                self.0
                    .close_link_because(&format!("Message too long: {len} > {limit}"));
                return Ok(());
            }
        }
        match from_frame::<ToRunner>(frame) {
            Ok(ToRunner::Request { id, request }) => {
                if matches!(*request, RunnerRequest::Hello(_)) {
                    let probed = self.0.declares_on_hello.lock().unwrap().take();
                    if let Some(harnesses) = probed {
                        self.0.send_from_runner(FromRunner::Event(Sequenced {
                            seq: 1,
                            event: RunnerEvent::HarnessVersions { harnesses },
                        }));
                    }
                }
                if let RunnerRequest::Session {
                    op: SessionOp::Kill | SessionOp::ReapNode { .. },
                    ..
                } = &*request
                {
                    let first = self.0.before_stop_reply.lock().unwrap().take();
                    if let Some(message) = first {
                        self.0.send_from_runner(message);
                    }
                }
                let reply = self.0.answer(&request);
                self.0.requests.lock().unwrap().push(*request);
                self.0.send_from_runner(FromRunner::Reply { id, reply });
            }
            Ok(other) => self.0.others.lock().unwrap().push(other),
            Err(e) => panic!("{e}"),
        }
        Ok(())
    }
}

pub(super) struct FakeProvider(Arc<FakeEnd>);

impl RunnerProvider for FakeProvider {
    fn assign(&self, _request: &AssignmentRequest) -> Assignment {
        if *self.0.panics.lock().unwrap() {
            panic!("the provider panics");
        }
        if let Some(answer) = self.0.answer.lock().unwrap().clone() {
            return answer;
        }
        match self.0.assign_to.lock().unwrap().clone() {
            Some(id) => Assignment::Runner(RunnerId::new(id)),
            None => Assignment::Embedded,
        }
    }

    fn open_link(
        &self,
        _runner: &RunnerId,
        inbound: Arc<dyn FrameSink>,
    ) -> Result<Box<dyn FrameLink>, String> {
        if !*self.0.reachable.lock().unwrap() {
            return Err("unreachable".into());
        }
        *self.0.inbound.lock().unwrap() = Some(inbound);
        if *self.0.through_tokio.lock().unwrap() {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<RunnerFrame>();
            let writer = FakeLink(self.0.clone());
            tokio::runtime::Handle::current().spawn(async move {
                while let Some(frame) = rx.recv().await {
                    let _ = writer.send(frame);
                }
            });
            return Ok(Box::new(TokioLink(tx)));
        }
        Ok(Box::new(FakeLink(self.0.clone())))
    }

    fn forget(&self, run_id: &str) {
        self.0.forgotten.lock().unwrap().push(run_id.to_string());
    }

    fn runner_drain_lifted(&self, runner: &RunnerId) {
        self.0.lifted.lock().unwrap().push(runner.clone());
    }
}

/// A link whose `send` only wakes the task that writes.
pub(super) struct TokioLink(tokio::sync::mpsc::UnboundedSender<RunnerFrame>);

impl FrameLink for TokioLink {
    fn send(&self, frame: RunnerFrame) -> Result<(), LinkDown> {
        self.0.send(frame).map_err(|e| LinkDown(e.to_string()))
    }
}

pub(super) struct EchoApi;

impl AgentApi for EchoApi {
    fn call(&self, call: AgentCall) -> BoxFuture<'static, AgentReply> {
        Box::pin(async move {
            AgentReply {
                id: call.id,
                status: 200,
                headers: vec![],
                body: call.path.into_bytes(),
            }
        })
    }
}

pub(super) struct World {
    pub(super) end: Arc<FakeEnd>,
    pub(super) registry: Arc<RunnerRegistry>,
    pub(super) events: tokio::sync::mpsc::UnboundedReceiver<Sequenced>,
    /// What the Runners declared at the opening of their links.
    pub(super) declared: tokio::sync::mpsc::UnboundedReceiver<Declaration>,
    pub(super) repo: tempfile::TempDir,
    pub(super) wiring: RemoteWiring,
}

/// A registry over an embedded Runner and the fake provided one, and a
/// repository with an `origin`.
pub(super) fn world() -> World {
    world_with_git(Arc::new(DaemonCredentials))
}

/// [`world`], its git operations asking `network_git` for their credentials.
pub(super) fn world_with_git(network_git: Arc<dyn NetworkGit>) -> World {
    world_with(
        network_git,
        RemoteTimeouts {
            heartbeat: Duration::from_millis(300),
            ..RemoteTimeouts::default()
        },
    )
}

/// [`world`], the daemon waiting on the Runner as `timeouts` say.
pub(super) fn world_timed(timeouts: RemoteTimeouts) -> World {
    world_with(Arc::new(DaemonCredentials), timeouts)
}

fn world_with(network_git: Arc<dyn NetworkGit>, timeouts: RemoteTimeouts) -> World {
    let end = FakeEnd::new();
    let (tx, events) = tokio::sync::mpsc::unbounded_channel();
    let (declared_tx, declared) = tokio::sync::mpsc::unbounded_channel();
    let local: Arc<dyn Runner> = runner(Arc::new(FakeTmux::default()), Arc::new(Discard));
    let wiring = RemoteWiring {
        local: local.clone(),
        provider: Arc::new(FakeProvider(end.clone())),
        api: Arc::new(EchoApi),
        git: network_git,
        events: tx,
        declared: declared_tx,
        runtime: tokio::runtime::Handle::current(),
        daemon_port: 7000,
        drains: tokio::sync::mpsc::unbounded_channel().0,
        timeouts,
    };
    let connector: Arc<dyn RunnerConnector> = Arc::new(wiring.clone());
    let registry = RunnerRegistry::new(local, Some(wiring.provider.clone()), Some(connector));
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q"]);
    git(repo.path(), &["remote", "add", "origin", "/nowhere.git"]);
    World {
        end,
        registry,
        events,
        declared,
        repo,
        wiring,
    }
}

pub(super) fn git(dir: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

pub(super) fn command(run: &str, working_dir: PathBuf, prompt: String) -> NodeCommand {
    NodeCommand {
        key: AttemptKey::new(run, "n", 1, 1),
        session: format!("pdo-{run}-n-iter-1"),
        repo: "/repo".into(),
        branch: None,
        secondary_repos: vec![],
        profile: None,
        skills: vec![],
        working_dir,
        prompt,
        tail: NodeTail::Script {
            timeout_secs: 1,
            env: vec![],
        },
        sandbox: None,
        turn_end_hook: false,
        interactive: false,
        session_env: vec![],
        iterations: crate::domain::contract::Iterations::InSequence,
    }
}

/// Assign `run`, then restore it as cloned under `/runner/<run>` (what the
/// clone at creation would record).
pub(super) fn assigned(w: &World, run: &str) {
    let affectation = w
        .registry
        .assign(&AssignmentRequest::new(run), w.repo.path());
    assert_eq!(affectation.runner(), Some(RunnerId::new("r1")));
    w.registry.restore(
        run,
        &RunnerId::new("r1"),
        w.repo.path(),
        &PathBuf::from("/runner").join(run),
        None,
    );
}
