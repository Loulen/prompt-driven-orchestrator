//! The daemon's end of a Runner an extension provides (CORE-388).
//!
//! [`RemoteRunner`] implements the [`Runner`](crate::Runner) port over the
//! frames the extension carries. Only coarse operations cross the link
//! (launches, deliveries, session gestures, the preparation of a cloned
//! workspace); the reads are answered by the daemon's **mirror** of the Run —
//! its worktree as for an embedded Run, moved to the Runner's branch after
//! every node — and the liveness probes by a cache the Runner's heartbeat
//! feeds ([`ProbeCache`]). The paths of the daemon are rewritten to the
//! Runner's on the way out ([`Placement`]).

mod clone_state;
mod entrusted;
mod exchange;
mod inbound;
mod last_delta;
mod mirror;
mod no_repository;
mod off_workers;
mod opening;
mod passthrough;
mod port;
mod ports;
mod private_dir;
mod provided;
mod purge;
mod refused;
pub(crate) use refused::told as refusal_told;
mod resume_point;
mod runs;
mod secrets;
mod seeded_skills;
mod sent_files;
mod session_run;
mod terminal;
mod timeouts;
mod tmux;
mod workspaces;

pub use timeouts::RemoteTimeouts;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use pdo_extension_api::{FrameLink, RunnerId, RunnerProvider};
use tokio::sync::mpsc::UnboundedSender;

use crate::application::registry::{runner_name, Declaration, ProvidedRunner, RunnerConnector};
use crate::application::relay::{AgentApi, NetworkGit};
use crate::application::{Runner, RunnerUnreachable};
use crate::domain::contract::wire::{RequestId, StreamId};
use crate::domain::contract::{AttemptKey, DiskReport, Reply, Sequenced, OLDEST_PROTOCOL};
use crate::domain::guarantees::ProbeCache;
use crate::domain::session_end::naming_the_runner;
use runs::RunOnRunner;

pub use tmux::RemoteTmux;

/// What the daemon's end of every provided Runner shares.
#[derive(Clone)]
pub struct RemoteWiring {
    /// The embedded Runner: the mirror's worktrees and every read.
    pub local: Arc<dyn Runner>,
    pub provider: Arc<dyn RunnerProvider>,
    pub api: Arc<dyn AgentApi>,
    pub git: Arc<dyn NetworkGit>,
    /// Where the reliable events of the Runners go: the decision side's
    /// consumer, which rules on them and acknowledges them.
    pub events: UnboundedSender<Sequenced>,
    /// Where the sessions a Runner declares at the opening of a link go
    /// (CORE-502): the decision side's consumer, which reattaches or stops
    /// them.
    pub declared: UnboundedSender<Declaration>,
    pub runtime: tokio::runtime::Handle,
    pub timeouts: RemoteTimeouts,
    /// The daemon's port: its URL in a prompt is the Runner's relay there.
    pub daemon_port: u16,
    /// Where a Runner's Drain on its stop signal goes (ADR-0133): the Runner
    /// and the delay it asks for a node at work to end its turn.
    pub drains: UnboundedSender<(RunnerId, Duration)>,
}

impl RunnerConnector for RemoteWiring {
    fn connect(&self, id: &RunnerId) -> Arc<dyn ProvidedRunner> {
        RemoteRunner::new(id.clone(), self.clone())
    }
}

/// The reply of the Runner, or why none will come.
type Answered = Result<Reply, RunnerUnreachable>;

/// One reply awaited.
enum Pending {
    Blocking(std::sync::mpsc::Sender<Answered>),
    Async(tokio::sync::oneshot::Sender<Answered>),
}

impl Pending {
    fn answer(self, reply: Answered) {
        match self {
            Pending::Blocking(tx) => {
                let _ = tx.send(reply);
            }
            Pending::Async(tx) => {
                let _ = tx.send(reply);
            }
        }
    }
}

struct State {
    link: Option<Arc<dyn FrameLink>>,
    /// Which opening of the link is current: a closing of an older one is
    /// ignored.
    generation: u64,
    /// The last opening of the link that closed.
    closed_generation: u64,
    next_id: RequestId,
    pending: HashMap<RequestId, Pending>,
    runs: HashMap<String, RunOnRunner>,
    probes: ProbeCache,
    streams: HashMap<StreamId, tokio::sync::mpsc::Sender<Vec<u8>>>,
    next_stream: StreamId,
    lost: Option<String>,
    /// How the Runner names itself (its `--name`, said at the handshake):
    /// what its own causes say, rewritten to [`RemoteRunner::name`].
    own_name: Option<String>,
    /// The version the current link settled on ([`OLDEST_PROTOCOL`] while it
    /// opens): every frame sent says it, and what the link carries follows it.
    protocol: u32,
    /// The revision the current link settled on (0 while it opens): what
    /// the daemon may ask beyond the version itself.
    revision: u32,
    /// The last *Santé du disque* the Runner reported, when the daemon got it
    /// (ISO, and as an instant for its age).
    disk: Option<(DiskReport, String, Instant)>,
    /// The Tentatives whose Fin de nœud wrote the whole transcript into the
    /// mirror: a delta of them is late, and left out.
    transcripts_ended: HashSet<AttemptKey>,
    /// The ended Tentatives whose last delta came (revision 8): closed, no
    /// delta of them is taken any more.
    last_delta_taken: HashSet<AttemptKey>,
    /// The file the mirror took a delta of, per live Tentative (its
    /// conversation folder, its name): its length is what the daemon says
    /// at a new link.
    relayed: HashMap<AttemptKey, (std::path::PathBuf, String)>,
    /// The Instance the current link's Welcome said (ADR-0133): which
    /// process of the Runner answers.
    instance: Option<String>,
    /// The versions of its harnesses it last declared (revision 10): its
    /// Welcome's, then each event's; `None` from a Runner that declares none.
    harnesses: Option<crate::domain::contract::HarnessVersions>,
    /// The opening of the link (its `generation`) during which the Runner
    /// last sent its versions by event: a Welcome of that opening, built
    /// before, does not replace them.
    harnesses_heard: u64,
}

/// The daemon's end of one provided Runner.
pub struct RemoteRunner {
    id: RunnerId,
    /// How its provider names it to people ([`RunnerProvider::runner_name`]):
    /// what every message of it says.
    name: String,
    wiring: RemoteWiring,
    state: Mutex<State>,
    /// Serializes the opening of the link.
    opening: Mutex<()>,
    /// Serializes the writes of the mirror's transcripts (deltas, Fin de nœud).
    transcripts: Mutex<()>,
    /// The port streams of the mounts de port on the current link (revision 8).
    ports: Arc<crate::adapters::port_pipe::PortStreams>,
    /// How many frames the Runner sent on its links: a wait on it that saw
    /// none come is a silence.
    heard: std::sync::atomic::AtomicU64,
    /// `heard + 1` when the Runner left the opening of a port stream
    /// unanswered without a frame meanwhile, 0 never: while `heard` stays
    /// there, the next opening waits on it only briefly.
    silent_at: std::sync::atomic::AtomicU64,
    me: Weak<RemoteRunner>,
}

impl RemoteRunner {
    pub fn new(id: RunnerId, wiring: RemoteWiring) -> Arc<Self> {
        let heartbeat = wiring.timeouts.heartbeat;
        let name = runner_name(wiring.provider.as_ref(), &id);
        Arc::new_cyclic(|me| Self {
            id,
            name,
            wiring,
            state: Mutex::new(State {
                link: None,
                generation: 0,
                closed_generation: 0,
                next_id: 1,
                pending: HashMap::new(),
                runs: HashMap::new(),
                probes: ProbeCache::new(heartbeat),
                streams: HashMap::new(),
                next_stream: 1,
                lost: None,
                own_name: None,
                protocol: OLDEST_PROTOCOL,
                revision: 0,
                disk: None,
                transcripts_ended: HashSet::new(),
                last_delta_taken: HashSet::new(),
                relayed: HashMap::new(),
                instance: None,
                harnesses: None,
                harnesses_heard: 0,
            }),
            opening: Mutex::new(()),
            transcripts: Mutex::new(()),
            ports: Default::default(),
            heard: Default::default(),
            silent_at: Default::default(),
            me: me.clone(),
        })
    }

    /// A cause the Runner wrote, naming it as its provider does (CORE-405).
    fn as_shown(&self, cause: &str) -> String {
        match self.state().own_name.clone() {
            Some(own) => naming_the_runner(cause, &own, &self.name),
            None => cause.to_string(),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests;
