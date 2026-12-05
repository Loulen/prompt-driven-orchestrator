//! One installed extension the supervisor knows, as it keeps it.

use std::sync::Arc;
use std::time::Instant;

use tokio::sync::oneshot;

use super::link::Link;
use super::store::{Origin, Record};
use super::supervisor::Target;
use super::view::{ExtensionKind, ExtensionState, ExtensionView, RestartView};

/// One installed extension the supervisor knows, running or not.
pub(super) struct Entry {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) version: String,
    pub(super) origin: Origin,
    pub(super) state: ExtensionState,
    pub(super) detail: Option<String>,
    /// Where its process listens; `None` while it has none.
    pub(super) target: Option<Target>,
    /// The id of its process, while it runs.
    pub(super) pid: Option<u32>,
    /// Asks the task that owns the process to stop it (or to stop waiting to
    /// start it again), and tells when done.
    pub(super) stop: Option<oneshot::Sender<oneshot::Sender<()>>>,
    pub(super) record: Option<Record>,
    /// The line to its hooks, which outlives its processes.
    pub(super) hooks: Arc<Link>,
    /// Changes whenever a gesture takes the extension's process over (a
    /// restart), so the task that was watching the old one gives way.
    pub(super) generation: u64,
    /// The crash the process had and how many the daemon puts up with.
    pub(super) crashes: Option<(u32, u32)>,
    /// When the process starts again, while it is restarting.
    pub(super) next_try_at: Option<Instant>,
}

impl Entry {
    pub(super) fn new(
        id: &str,
        name: &str,
        version: &str,
        origin: Origin,
        record: Option<Record>,
    ) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            version: version.to_string(),
            origin,
            state: ExtensionState::Starting,
            detail: None,
            target: None,
            pid: None,
            stop: None,
            record,
            hooks: Arc::new(Link::new(id)),
            generation: 0,
            crashes: None,
            next_try_at: None,
        }
    }
}

impl Entry {
    pub(super) fn view(&self) -> ExtensionView {
        ExtensionView {
            id: self.id.clone(),
            name: self.name.clone(),
            version: self.version.clone(),
            kind: ExtensionKind::Installed,
            state: self.state,
            detail: self.detail.clone(),
            source: match &self.origin {
                Origin::File { .. } => "From a file".to_string(),
                Origin::Release { repo, .. } => repo.clone(),
                Origin::Detached { .. } => "No Source".to_string(),
            },
            pid: self.pid,
            restart: self.crashes.map(|(attempt, max)| RestartView {
                attempt,
                max,
                next_try_in_ms: self
                    .next_try_at
                    .map(|at| at.saturating_duration_since(Instant::now()).as_millis() as u64),
            }),
        }
    }
}
