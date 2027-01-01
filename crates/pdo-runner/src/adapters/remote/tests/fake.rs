//! A fake Runner end answering the wire in process.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo_extension_api::{Assignment, AssignmentRequest, FrameSink, RunnerId};

use super::super::{RemoteTimeouts, RemoteWiring};
use super::fake_link::FakeProvider;
use crate::adapters::embedded::testing::{runner, FakeTmux};
use crate::application::registry::Declaration;
use crate::application::relay::{AgentApi, DaemonCredentials, NetworkGit, RunOwner};
use crate::application::transport::Discard;
use crate::application::{BoxFuture, Runner, RunnerConnector, RunnerRegistry};
use crate::domain::contract::wire::to_frame;
use crate::domain::contract::wire::MAX_FRAME_BYTES;
use crate::domain::contract::{
    AgentCall, AgentReply, AttemptKey, DeclaredSession, FromRunner, NodeCommand, NodeTail,
    PurgeReport, Reply, RunPrepared, RunnerEvent, RunnerRequest, Sequenced, ToRunner, Welcome,
    PROTOCOL_VERSION,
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
    /// Called with each request as it reaches the fake Runner, before it is
    /// recorded and answered.
    pub(super) on_request: Mutex<Option<OnRequest>>,
}

pub(super) type OnRequest = Arc<dyn Fn(&RunnerRequest) + Send + Sync>;

impl FakeEnd {
    fn new() -> Arc<Self> {
        let end = Arc::new(Self::default());
        *end.reachable.lock().unwrap() = true;
        *end.assign_to.lock().unwrap() = Some("r1".into());
        *end.frame_limit.lock().unwrap() = Some(MAX_FRAME_BYTES);
        end
    }

    pub(super) fn answer(&self, request: &RunnerRequest) -> Reply {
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

    pub(super) fn close_link_because(&self, detail: &str) {
        let inbound = self.inbound.lock().unwrap().clone().unwrap();
        inbound.closed(detail);
    }

    pub(super) fn send_from_runner(&self, message: FromRunner) {
        let inbound = self.inbound.lock().unwrap().clone().unwrap();
        inbound.frame(to_frame(&message));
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
        hosted: None,
        unopened: None,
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
        RunOwner::default(),
    );
}

/// What `act` returns, and what it logs on this thread from `WARN` up.
pub(super) fn warned<T>(act: impl FnOnce() -> T) -> (T, String) {
    #[derive(Clone, Default)]
    struct Logged(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Logged {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let logged = Logged::default();
    let writer = logged.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_max_level(tracing::Level::WARN)
        .finish();
    let returned = tracing::subscriber::with_default(subscriber, act);
    let text = String::from_utf8(logged.0.lock().unwrap().clone()).unwrap();
    (returned, text)
}
