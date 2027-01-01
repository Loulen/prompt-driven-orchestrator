//! The Agent de support: one interactive agent per Actor, in no Projet, with
//! the rights of its Actor (the token its launch hooks give). Opened with an
//! agentic profile or a custom combination and a first question, asked further
//! questions while it lives, read, closed. A Run de session executes it, which
//! holds no place: it opens on a full instance, on the Runner its provider
//! names, and is refused with why when none can carry it. Left without a
//! question, it closes on the machine of the daemon once nobody answers
//! « Still there? »; on a provided Runner it is set aside, and resumes its
//! conversation at the next question. Its folder receives the skills PDO
//! manages; the core's code at the instance's tag is cloned for it at the
//! first demand.

mod ask;
mod close;
mod former;
mod idle;
mod live;
mod open;
mod ports;
mod sources;
mod status;
mod typing;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

use pdo_extension_api::AssignmentRefusal;
use pdo_kernel::authorization::Denied;
use pdo_kernel::event_bus::{BroadcastEventBus, EventBus};
use pdo_kernel::extension_host::ExtensionHost;

pub use ask::ASK;
pub use idle::IDLE_WATCH_INTERVAL;
pub use open::SupportOpened;
pub use ports::{
    ChoiceRefusal, CoreRepository, ResolvedAgent, SupportAgents, SupportClock, SupportRuns,
    SupportSkills, SystemClock,
};
pub use sources::{CoreSourceAt, SupportSources, SOURCE};
pub use status::{StillThere, SupportAside, SupportPhase, SupportStatus};
pub use typing::Patience;

pub use crate::domain::support_run::{NotOpened, SupportOpening, SupportPlace};

use crate::application::agent_input::TypingLocks;
use crate::application::hosted::HostedRegistry;
use crate::application::ports::{NodeInputs, NodeQuestions, NodeWaits, Tmux};
use crate::application::session_ledger::SessionLedger;
use crate::domain::support::{support_dir, support_record_path, SupportAgent, SupportRecord};
use crate::domain::support_sources::CoreSourceRefusal;

/// Why a gesture on an Agent de support was not made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SupportError {
    Refused(Denied),
    /// The choice of agent does not resolve to one that can run here.
    Choice(ChoiceRefusal),
    /// No Runner can carry an agent on `harness`.
    Nowhere {
        harness: String,
        refusal: AssignmentRefusal,
    },
    /// An agent is open already: close it first, or open with `replace`.
    AlreadyOpen(Option<Box<SupportAgent>>),
    /// No agent is open to ask.
    NotOpen,
    /// Its Runner still prepares it: it reads no question yet.
    Preparing,
    /// It is set aside, and was not resumed: why.
    NotResumed(String),
    /// It reads no input: its harness starts, or a dialog holds its terminal.
    /// Nothing was typed.
    NotReading,
    /// The question is empty.
    EmptyQuestion,
    /// The question did not leave the agent's input, or tmux refused it.
    NotDelivered,
    /// The agent did not start, or did not end.
    Failed(String),
    /// The core's code was not given.
    CoreSource(CoreSourceRefusal),
}

/// What the Agents de support read and drive their sessions with.
pub struct SupportSessions {
    pub tmux: Arc<dyn Tmux>,
    /// The Runs that execute them.
    pub runs: Arc<dyn SupportRuns>,
    /// Their records, which follow their Runs.
    pub records: Arc<HostedRegistry>,
    /// The wait of their agent for its person.
    pub waits: Arc<dyn NodeWaits>,
    /// The Profil de saisie of their harness.
    pub inputs: Arc<dyn NodeInputs>,
    /// The native question their agent asks.
    pub questions: Arc<dyn NodeQuestions>,
    /// One writer at a time in a terminal, with the other gestures that type.
    pub typing: Arc<TypingLocks>,
}

/// The Agents de support of the daemon, one per Actor.
pub struct Support {
    sessions: SupportSessions,
    agents: Arc<dyn SupportAgents>,
    host: Arc<dyn ExtensionHost>,
    ledger: Arc<SessionLedger>,
    /// The daemon's state folder for the Agents de support: one folder per
    /// Actor under it, for what is remembered of theirs.
    root: PathBuf,
    clock: Arc<dyn SupportClock>,
    /// How long a question waits for an agent to read it.
    patience: Patience,
    /// Where the changes of an agent go: the bus, hence `/ws`.
    events: Arc<dyn EventBus>,
    /// The clock of every live agent, by session.
    idle: Mutex<HashMap<String, idle::Watched>>,
    /// How many clocks were started.
    starts: AtomicU64,
    /// Held while the agent of an Actor opens: two openings never leave two.
    opening: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Held while an agent set aside is given a question, by session.
    resuming: TypingLocks,
    /// The skills and the core's code its agents read; `None`: none.
    sources: Option<Arc<SupportSources>>,
}

impl Support {
    /// The agents `sessions` executes, what they remember under `root`.
    pub fn new(
        sessions: SupportSessions,
        agents: Arc<dyn SupportAgents>,
        host: Arc<dyn ExtensionHost>,
        ledger: Arc<SessionLedger>,
        root: PathBuf,
    ) -> Self {
        Self {
            sessions,
            agents,
            host,
            ledger,
            root,
            clock: Arc::new(SystemClock),
            patience: Patience::default(),
            events: Arc::new(BroadcastEventBus::new(1)),
            idle: Mutex::default(),
            starts: AtomicU64::new(0),
            opening: Mutex::default(),
            resuming: TypingLocks::default(),
            sources: None,
        }
    }

    /// The same, its agents reading the skills and the core's code of
    /// `sources`.
    pub fn with_sources(mut self, sources: Arc<SupportSources>) -> Self {
        self.sources = Some(sources);
        self
    }

    /// The same, telling the changes of its agents on `events`.
    pub fn with_events(mut self, events: Arc<dyn EventBus>) -> Self {
        self.events = events;
        self
    }

    /// The same, on `clock`.
    pub fn with_clock(mut self, clock: Arc<dyn SupportClock>) -> Self {
        self.clock = clock;
        self
    }

    /// The same, a question waiting `patience` for its agent.
    pub fn with_patience(mut self, patience: Patience) -> Self {
        self.patience = patience;
        self
    }

    /// The record of the session `session`; empty when none was written or
    /// it does not read.
    fn record(&self, session: &str) -> SupportRecord {
        std::fs::read_to_string(self.record_path(session))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn write_record(&self, session: &str, record: &SupportRecord) -> Result<(), String> {
        let path = self.record_path(session);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(record).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| e.to_string())
    }

    /// Change what is remembered of `session`; a failure is a warning.
    fn remember(&self, session: &str, change: impl FnOnce(&mut SupportRecord)) {
        let before = self.record(session);
        let mut record = before.clone();
        change(&mut record);
        if record == before {
            return;
        }
        if let Err(e) = self.write_record(session, &record) {
            tracing::warn!("Support agent {session}: its record was not written: {e}");
        }
    }

    fn record_path(&self, session: &str) -> PathBuf {
        support_record_path(&support_dir(&self.root, session))
    }
}
