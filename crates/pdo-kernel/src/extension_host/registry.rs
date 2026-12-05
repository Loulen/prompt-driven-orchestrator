//! The registered extensions and the services the daemon plugs into them,
//! shared by the extension host and each extension's `Host`.

use std::sync::{Arc, OnceLock};

use pdo_extension_api::{Extension, Manifest};

use super::{
    HostedSessions, NodeWrites, PublicUrls, RunCreator, RunHistory, RunViews, RunnerSignals,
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
    pub(super) registered: Vec<Registered>,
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
    /// What learns that a provided Runner is lost, for `Host::runner_lost`
    /// (API 0.41), once the daemon wired its contexts.
    pub(super) runner_signals: OnceLock<Arc<dyn RunnerSignals>>,
}
