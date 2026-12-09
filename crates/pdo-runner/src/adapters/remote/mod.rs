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

mod exchange;
mod inbound;
mod mirror;
mod off_workers;
mod passthrough;
mod port;
mod provided;
mod runs;
mod workspaces;
pub(crate) use port::{ALREADY_LAUNCHED, HARNESS_MISSING};
mod timeouts;
mod tmux;

pub use timeouts::RemoteTimeouts;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

use anyhow::{anyhow, bail};
use pdo_extension_api::{FrameLink, RunnerId, RunnerProvider};
use tokio::sync::mpsc::UnboundedSender;
use tracing::info;

use crate::application::registry::{runner_name, ProvidedRunner, RunnerConnector};
use crate::application::relay::{AgentApi, NetworkGit};
use crate::application::Runner;
use crate::domain::contract::wire::{RequestId, StreamId};
use crate::domain::contract::{
    AttemptKey, DiskReport, Hello, Reply, RunnerRequest, Sequenced, Welcome, OLDEST_PROTOCOL,
};
use crate::domain::guarantees::ProbeCache;
use crate::domain::session_end::naming_the_runner;
use runs::RunOnRunner;

pub use tmux::RemoteTmux;

use inbound::Inbound;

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
    pub runtime: tokio::runtime::Handle,
    pub timeouts: RemoteTimeouts,
    /// The daemon's port: its URL in a prompt is the Runner's relay there.
    pub daemon_port: u16,
}

impl RunnerConnector for RemoteWiring {
    fn connect(&self, id: &RunnerId) -> Arc<dyn ProvidedRunner> {
        RemoteRunner::new(id.clone(), self.clone())
    }
}

/// One reply awaited.
enum Pending {
    Blocking(std::sync::mpsc::Sender<Reply>),
    Async(tokio::sync::oneshot::Sender<Reply>),
}

impl Pending {
    fn answer(self, reply: Reply) {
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
    /// The last *Santé du disque* the Runner reported, when the daemon got it
    /// (ISO, and as an instant for its age).
    disk: Option<(DiskReport, String, Instant)>,
    /// The Tentatives whose Fin de nœud wrote the whole transcript into the
    /// mirror: a delta of them is late, and left out.
    transcripts_ended: HashSet<AttemptKey>,
    /// The file the mirror took a delta of, per live Tentative (its
    /// conversation folder, its name): its length is what the daemon says
    /// at a new link.
    relayed: HashMap<AttemptKey, (std::path::PathBuf, String)>,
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
                disk: None,
                transcripts_ended: HashSet::new(),
                relayed: HashMap::new(),
            }),
            opening: Mutex::new(()),
            transcripts: Mutex::new(()),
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

    /// The open link, opened (and handshaken) when there is none.
    fn link(&self) -> anyhow::Result<Arc<dyn FrameLink>> {
        if let Some(lost) = &self.state().lost {
            bail!("the Runner `{}` was declared lost: {lost}", self.name);
        }
        if let Some(link) = self.state().link.clone() {
            return Ok(link);
        }
        let _opening = self.opening.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(link) = self.state().link.clone() {
            return Ok(link);
        }
        let generation = {
            let mut state = self.state();
            state.generation += 1;
            // The opening speaks the oldest version: any spoken peer reads it.
            state.protocol = OLDEST_PROTOCOL;
            state.generation
        };
        let inbound = Arc::new(Inbound {
            runner: self.me.clone(),
            generation,
        });
        let link: Arc<dyn FrameLink> = Arc::from(
            self.wiring
                .provider
                .open_link(&self.id, inbound)
                .map_err(|e| anyhow!("cannot reach the Runner `{}`: {e}", self.name))?,
        );
        let hello = Hello::current();
        let welcome = self.exchange_on(
            &link,
            RunnerRequest::Hello(hello.clone()),
            self.wiring.timeouts.command,
        );
        let welcome: Welcome = match welcome.and_then(|v| Ok(serde_json::from_value(v)?)) {
            Ok(w) => w,
            Err(e) => {
                link.close();
                bail!("the Runner `{}` did not open the link: {e:#}", self.name);
            }
        };
        if !hello.protocols.contains(&welcome.protocol) {
            link.close();
            bail!(
                "the Runner `{}` speaks protocol {}, this daemon {:?}",
                self.name,
                welcome.protocol,
                hello.protocols
            );
        }
        info!(
            "runner link open: `{}` ({}) speaks protocol {} revision {}",
            self.name, welcome.runner, welcome.protocol, welcome.revision
        );
        {
            let mut state = self.state();
            if state.closed_generation == generation {
                bail!(
                    "the link to the Runner `{}` closed while it opened",
                    self.name
                );
            }
            state.link = Some(link.clone());
            state.own_name = Some(welcome.runner.clone());
            state.protocol = welcome.protocol;
            state.probes.beat(Instant::now());
        }
        // What the Runner still holds unacknowledged comes again.
        self.notify(&link, RunnerRequest::ResendUnacknowledged);
        if welcome.revision >= crate::domain::contract::TRANSCRIPT_RELAY_REVISION {
            self.tell_mirror_lengths(&link);
        }
        Ok(link)
    }
}

#[cfg(test)]
mod tests;
