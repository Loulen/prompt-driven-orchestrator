//! The registered extensions and the services the daemon plugs into them,
//! shared by the extension host and each extension's `Host`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use pdo_extension_api::{Extension, Manifest, SandboxFloor};

use super::{
    HostedSessions, NodeWrites, PublicUrls, RunCreator, RunHistory, RunViews, RunnerSignals,
    SessionCaps,
};
use crate::attributes::AttributeStore;
use crate::delivery::Delivery;
use crate::event_bus::EventBus;
use crate::project_names::ProjectNames;

/// One registered extension.
pub(super) struct Registered {
    pub(super) manifest: Manifest,
    pub(super) extension: Arc<dyn Extension>,
    pub(super) delivery: Delivery,
}

/// The registered extensions and the services the daemon plugs in.
#[derive(Default)]
pub(super) struct Registry {
    /// The registered extensions, in registration order. Changes while the
    /// daemon runs (an extension installed or removed): read it through
    /// [`Registry::snapshot`], never hold the lock across a call into an
    /// extension.
    registered: RwLock<Arc<Vec<Arc<Registered>>>>,
    /// Where each extension's data folder is, once the host started: what an
    /// extension added later is started with.
    pub(super) data_root: OnceLock<PathBuf>,
    pub(super) attributes: OnceLock<Arc<dyn AttributeStore>>,
    pub(super) bus: OnceLock<Arc<dyn EventBus>>,
    /// What creates a Run for `Host::create_run`, once the daemon wired
    /// its contexts.
    pub(super) runs: OnceLock<Arc<dyn RunCreator>>,
    /// The names of the Projets for `Host::project_name` (API 0.11), once
    /// the daemon plugged its table.
    pub(super) project_names: OnceLock<Arc<ProjectNames>>,
    /// What shows a Run to `Host::presences` and `Host::run_cost` (API
    /// 0.12), once the daemon wired its contexts.
    pub(super) run_views: OnceLock<Arc<dyn RunViews>>,
    /// What reads the history of the Runs for `Host::runs`,
    /// `Host::run_events` and `Host::run_steering`, once the daemon
    /// wired its contexts.
    pub(super) run_history: OnceLock<Arc<dyn RunHistory>>,
    /// What holds the Sessions hébergées for `Host::open_session` and the
    /// other gestures of API 0.19, once the daemon wired its contexts.
    pub(super) hosted: OnceLock<Arc<dyn HostedSessions>>,
    /// What writes into the sessions of the Nodes for
    /// `Host::write_to_node` (API 0.23), once the daemon wired its contexts.
    pub(super) node_writes: OnceLock<Arc<dyn NodeWrites>>,
    /// What resolves the instance's Public URL for `Host::public_url` (API
    /// 0.40), once the daemon wired its contexts.
    pub(super) public_url: OnceLock<Arc<dyn PublicUrls>>,
    /// What resolves the effective session cap for `Host::session_cap`,
    /// once the daemon wired its contexts.
    pub(super) session_cap: OnceLock<Arc<dyn SessionCaps>>,
    /// What reads the versions of the harnesses for `Host::harness_versions`,
    /// once the daemon wired its contexts.
    pub(super) harness_versions: OnceLock<Arc<dyn super::HarnessVersionSource>>,
    /// What learns that a provided Runner is lost, for `Host::runner_lost`
    /// (API 0.41), once the daemon wired its contexts.
    pub(super) runner_signals: OnceLock<Arc<dyn RunnerSignals>>,
    /// How many hold back [`super::ExtensionHost::started`].
    pub(super) starting: tokio::sync::watch::Sender<usize>,
    /// The Plancher imposé each extension poses (`Host::impose_sandbox`).
    pub(super) sandbox_floors: Mutex<BTreeMap<String, SandboxFloor>>,
}

impl Registry {
    pub(super) fn new(registered: Vec<Registered>) -> Self {
        Self {
            registered: RwLock::new(Arc::new(registered.into_iter().map(Arc::new).collect())),
            ..Self::default()
        }
    }

    /// The extensions registered now, in registration order. A cheap copy:
    /// what is added or removed afterwards is not in it.
    pub(super) fn snapshot(&self) -> Arc<Vec<Arc<Registered>>> {
        self.registered
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Replace the list with `change` applied to a copy of it, under the
    /// write lock: two changes never lose each other.
    pub(super) fn change<T>(&self, change: impl FnOnce(&mut Vec<Arc<Registered>>) -> T) -> T {
        let mut guard = self.registered.write().unwrap_or_else(|e| e.into_inner());
        let mut next = Vec::clone(&guard);
        let out = change(&mut next);
        *guard = Arc::new(next);
        out
    }
}
