//! The Sessions hébergées (ADR-0092): the agent of an extension the core
//! holds, executed by a Run of its own (a **Run de session**). Opened,
//! relaunched, configured, zoomed, typed into, terminated and forgotten on an
//! extension's gesture (each an Opération on the Ressource `session`), recorded
//! in their Run's log. Their agent may declare it waits for a person (`pdo
//! wait-user`, or its harness's question tool) and publish Artefacts live. The
//! detail of a session reads and drives it by its id, from any Poste.
//!
//! The sessions a daemon before the Runs de session recorded stay readable, are
//! watched to their end, and are relaunched as a Run.

mod by_id;
mod gestures;
mod lifecycle;
mod live;
mod open;
pub mod ports;
mod projects;
mod registry;
mod relaunch;
mod resume;
mod wait;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use pdo_extension_api::LiveArtifact;
use pdo_kernel::extension_host::ExtensionHost;

pub use by_id::HostedByIdError;
pub use gestures::{HostedZoomError, FORGET, TYPE, ZOOM};
pub use lifecycle::TERMINATE;
pub use open::OPEN;
pub use ports::{HostedRuns, HostedStore};
pub(crate) use projects::WithHosted;
pub use registry::HostedRegistry;
pub use relaunch::{CONFIGURE, RELAUNCH};
pub use resume::{RESUME, SET_ASIDE};
pub use wait::{HostedWaitError, WAIT_USER};

use crate::application::declared_wait::{DeclareWait, TypedInput};
use crate::application::native_answer::LiftOnAnswer;
use crate::application::ports::{NodeWaits, Tmux};
use crate::application::session_ledger::SessionLedger;

/// The ports of the Sessions hébergées, as the composition root plugs them.
pub struct HostedPorts {
    pub store: Arc<dyn HostedStore>,
    pub runs: Arc<dyn HostedRuns>,
}

/// The Sessions hébergées of every extension, and their gestures.
pub struct Hosted {
    registry: Arc<HostedRegistry>,
    tmux: Arc<dyn Tmux>,
    host: Arc<dyn ExtensionHost>,
    ledger: Arc<SessionLedger>,
    runs: Arc<dyn HostedRuns>,
    /// The Runs' own wait, for a session's: its Operations are asked here, on
    /// the session.
    waits: Arc<dyn NodeWaits>,
    declare: DeclareWait,
    answer: LiftOnAnswer,
    /// The sessions a person typed into: shared with the terminals, so the
    /// Enter that follows lifts a declared wait.
    typed: Arc<TypedInput>,
    /// The Artefacts live of each session, as last published.
    live_seen: Mutex<HashMap<String, Vec<LiveArtifact>>>,
}

impl Hosted {
    /// The Sessions hébergées `ports.store` holds, then those of the Runs that
    /// follow; `typed` is shared with the terminals.
    pub fn new(
        ports: HostedPorts,
        tmux: Arc<dyn Tmux>,
        host: Arc<dyn ExtensionHost>,
        ledger: Arc<SessionLedger>,
        waits: Arc<dyn NodeWaits>,
        typed: Arc<TypedInput>,
    ) -> Self {
        let HostedPorts { store, runs } = ports;
        Self {
            registry: Arc::new(HostedRegistry::load(store, host.clone(), ledger.clone())),
            declare: DeclareWait::new(waits.clone(), tmux.clone(), typed.clone(), host.clone()),
            answer: LiftOnAnswer::new(waits.clone(), typed.clone(), host.clone()),
            tmux,
            host,
            ledger,
            runs,
            waits,
            typed,
            live_seen: Mutex::default(),
        }
    }

    /// The records, as the sweep, the terminals, the Host and the Runs read
    /// them.
    pub fn registry(&self) -> &Arc<HostedRegistry> {
        &self.registry
    }

    /// Why no session opens in a folder of the daemon's machine now; `None`
    /// when one can.
    pub fn path_refused(&self) -> Option<String> {
        self.runs.path_refused()
    }
}
