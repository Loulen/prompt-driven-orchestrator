//! The sessions of the extensions follow the log of their Run: every event
//! recorded there, read again as the session it leaves, before anyone hears of
//! the event.

use std::path::Path;
use std::sync::Arc;

use pdo_extension_api::WaitReason;
use pdo_runner::application::RunnerRegistry;
use pdo_session::domain::hosted::HostedRecord;
use pdo_session::domain::names::{session_run_session_name, HOSTED_NODE};
use tracing::warn;

use crate::application::paths::{run_dir_with, shared_tree_in};
use crate::application::ports::{EventStore, InstanceSettings, SessionRecords};
use crate::application::settings::public_url_with;
use crate::domain::blackboard;
use crate::domain::event::{Event, EventKind};
use crate::domain::projection::project;
use crate::domain::run_summary::RunSummary;
use crate::domain::session_run::record::{record_of, Place};
use crate::domain::session_run::{working_dir, SESSION};
use crate::domain::state::{RunState, RunStatus, SetAsidePhase};
use crate::RunsOptions;

/// Where the session of `run` works and publishes its Artefacts live, on the
/// daemon's side.
pub(crate) fn place_of(daemon_root: &Path, run: &RunState) -> Option<Place> {
    let session = run.session.as_ref()?;
    let tree = shared_tree_in(&run_dir_with(daemon_root, run), run.place.no_repo);
    Some(Place {
        cwd: working_dir(session, &tree).to_path_buf(),
        live_dir: blackboard::live_dir(&tree.join(".pdo").join("artifacts"), HOSTED_NODE, 1),
    })
}

/// Keeps each session of an extension at its Run's last event.
pub struct SessionBook {
    pub(crate) store: Arc<dyn EventStore>,
    pub(crate) records: Arc<dyn SessionRecords>,
    pub(crate) runners: Arc<RunnerRegistry>,
    pub(crate) settings: Arc<dyn InstanceSettings>,
    pub(crate) options: RunsOptions,
}

impl SessionBook {
    /// `event` was just recorded: its Run's session, if it has one, follows.
    pub(crate) async fn note(&self, event: &Event) {
        let opens = event.kind == EventKind::RunStarted
            && event.payload.as_ref().is_some_and(|p| {
                let session = p.get(SESSION);
                session.is_some_and(|s| !s.is_null())
            });
        if opens || self.record(&event.run_id).is_some() {
            self.follow(&event.run_id).await;
        }
    }

    /// The session of the Run `run_id`, as it stands.
    pub(crate) fn record(&self, run_id: &str) -> Option<HostedRecord> {
        self.records.by_id(&session_run_session_name(run_id))
    }

    /// Read the session of `run_id` again.
    pub(crate) async fn follow(&self, run_id: &str) {
        if let Some((record, seq)) = self.read(run_id).await {
            self.records.follow(record, seq);
        }
    }

    /// The sessions of `summaries`, as this daemon starts.
    pub(crate) async fn load(&self, summaries: &[RunSummary]) {
        let mut followed = Vec::new();
        for summary in summaries {
            if summary.session_of.is_some() && summary.status != RunStatus::Archived {
                followed.extend(self.read(&summary.run_id).await);
            }
        }
        if !followed.is_empty() {
            self.records.follow_at_boot(followed);
        }
    }

    async fn read(&self, run_id: &str) -> Option<(HostedRecord, i64)> {
        let events = match self.store.events(run_id).await {
            Ok(events) => events,
            Err(e) => {
                warn!("run {run_id}: its session is not up to date, its log is unread: {e:#}");
                return None;
            }
        };
        let run = project(&events)?;
        let place = place_of(&self.options.repo_root, &run)?;
        let aside = run.affectation.set_aside.as_deref();
        let resume_waits = aside.is_some_and(|aside| aside.phase == SetAsidePhase::Waiting);
        let wait = match run.status {
            RunStatus::WaitingForRunner => self.runner_wait(&run).await,
            _ if resume_waits => self.runner_wait(&run).await,
            _ => None,
        };
        let seq = events.last().and_then(|e| e.id).unwrap_or(0);
        Some((record_of(&events, place, wait, aside)?, seq))
    }

    /// Why `run` waits for a Runner, as its provider tells its creator.
    async fn runner_wait(&self, run: &RunState) -> Option<WaitReason> {
        let mut why = self
            .runners
            .wait_reason(&run.run_id, run.created_by.as_ref())?;
        if let Some(link) = why.link.as_deref().filter(|l| l.starts_with(['#', '/'])) {
            let url = public_url_with(self.settings.as_ref(), &self.options).await;
            why.link = Some(format!("{url}/{}", link.trim_start_matches('/')));
        }
        Some(why)
    }
}
