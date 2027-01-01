//! The history of the Runs an extension reads through its `Host`: the
//! Runs of a period, a Run's events, a Run's Messages de pilotage. Derived at
//! each read from the event log and the transcripts, nothing stored nor
//! memoized (ADR-0029). The same Runs as Stats: the reader's readable Runs
//! (`run` × `read`), the Pipelines absorptions applied (ADR-0077), the
//! Messages de pilotage read as Stats › Performance reads them (#790). The Runs
//! of a period leave the Runs de session out, as Stats does.

use std::sync::Arc;

use pdo_extension_api::{HistoricRun, HistoryUnread, NodeSteering, RunEvent, RunPeriod};
use pdo_kernel::authorization::authorize_read;
use pdo_kernel::extension_host::ExtensionHost;
use pdo_kernel::Actor;
use pdo_run::application::ports::EventWindow;
use pdo_run::application::read_access::read_of;
use pdo_run::domain::event::Event;
use pdo_run::domain::session_run::scope::Sessions;
use pdo_run::domain::session_run::SessionRun;
use pdo_workspace::domain::worktree_layout::node_tree_in;

use super::absorptions::load_resolver;
use super::performance::sessions::{main_session_steering, source_root};
use super::ports::{AbsorptionStore, RunEvents, RunFiles, RunFilesRoots, SessionTranscripts};
use super::readable::readable_runs;
use crate::domain::history::{
    agent_attempts, historic_run, period_bounds, run_event, started_payload, started_project,
    AgentAttempt,
};

pub struct ReadHistory {
    events: Arc<dyn RunEvents>,
    absorptions: Arc<dyn AbsorptionStore>,
    files: Arc<dyn RunFiles>,
    transcripts: Arc<dyn SessionTranscripts>,
    extensions: Arc<dyn ExtensionHost>,
}

fn failed(error: anyhow::Error) -> HistoryUnread {
    HistoryUnread::failed(error.to_string())
}

impl ReadHistory {
    pub fn new(
        events: Arc<dyn RunEvents>,
        absorptions: Arc<dyn AbsorptionStore>,
        files: Arc<dyn RunFiles>,
        transcripts: Arc<dyn SessionTranscripts>,
        extensions: Arc<dyn ExtensionHost>,
    ) -> Self {
        Self {
            events,
            absorptions,
            files,
            transcripts,
            extensions,
        }
    }

    /// The Runs started in `period` that `actor` may read, oldest first.
    pub async fn runs(
        &self,
        actor: &Actor,
        period: &RunPeriod,
    ) -> Result<Vec<HistoricRun>, HistoryUnread> {
        let (from, to) = period_bounds(period).map_err(|why| HistoryUnread::new(400, why))?;
        let resolver = load_resolver(self.absorptions.as_ref(), false)
            .await
            .map_err(failed)?;
        let readable = readable_runs(self.extensions.as_ref(), self.events.as_ref(), actor)
            .await
            .map_err(failed)?;
        let window = EventWindow {
            from: &from,
            to: &to,
            completed_only: false,
            runs: readable.as_ref(),
            sessions: Sessions::Hidden,
        };
        let starts = self.events.run_starts(None, window).await.map_err(failed)?;
        let mut runs = Vec::with_capacity(starts.len());
        for start in starts {
            let events = self.events.events(&start.run_id).await.map_err(failed)?;
            runs.push(historic_run(
                &start.run_id,
                &start.ts,
                &start.payload,
                &events,
                &resolver,
            ));
        }
        Ok(runs)
    }

    /// Every event of `run_id`, in the frozen shape of `/ws`.
    pub async fn events(
        &self,
        actor: &Actor,
        run_id: &str,
    ) -> Result<Vec<RunEvent>, HistoryUnread> {
        let events = self.readable_events(actor, run_id).await?;
        Ok(events.iter().filter_map(run_event).collect())
    }

    /// The Messages de pilotage of every agent attempt of `run_id`.
    pub async fn steering(
        &self,
        actor: &Actor,
        run_id: &str,
    ) -> Result<Vec<NodeSteering>, HistoryUnread> {
        let events = self.readable_events(actor, run_id).await?;
        let payload = started_payload(&events);
        let roots = self.files.roots(run_id, &payload, &events);
        let no_repo = pdo_run::application::paths::no_repo_of_started(&payload);
        let attempts = agent_attempts(&payload, &events);
        let transcripts = self.transcripts.clone();
        // The transcripts are read from disk, uncached: off the async workers.
        tokio::task::spawn_blocking(move || {
            steering_of(transcripts.as_ref(), &roots, no_repo, attempts)
        })
        .await
        .map_err(|error| HistoryUnread::failed(error.to_string()))
    }

    /// The events of `run_id` when `actor` may read it (`run` × `read` in the
    /// Projet recorded at its launch, `session` × `read` for a Run de session); `404` alike for a Run the log does not
    /// hold and for one `actor` may not read.
    async fn readable_events(
        &self,
        actor: &Actor,
        run_id: &str,
    ) -> Result<Vec<Event>, HistoryUnread> {
        let events = self.events.events(run_id).await.map_err(failed)?;
        let Some(project) = started_project(&events) else {
            return Err(HistoryUnread::not_found(run_id));
        };
        let session = SessionRun::of_started(&started_payload(&events));
        let session = session.map(|session| session.target(run_id));
        let read = read_of(run_id, project.as_deref(), session.as_ref());
        if authorize_read(self.extensions.as_ref(), actor, &read).is_err() {
            return Err(HistoryUnread::not_found(run_id));
        }
        Ok(events)
    }
}

/// The Messages de pilotage of each of `attempts`, read from its transcript
/// as Stats › Performance reads it.
fn steering_of(
    transcripts: &dyn SessionTranscripts,
    roots: &RunFilesRoots,
    no_repo: bool,
    attempts: Vec<AgentAttempt>,
) -> Vec<NodeSteering> {
    attempts
        .into_iter()
        .map(|attempt| {
            let root = source_root(&attempt.harness, &roots.claude_root, &roots.stores);
            // Where Stats › Performance reads it: the frozen run dir (the
            // Racine des Runs), the `work/` of a Run sans dépôt.
            let working_dir = node_tree_in(
                &roots.run_dir,
                no_repo,
                attempt.isolated,
                &attempt.node_id,
                attempt.iter,
            );
            let (messages, reason) = main_session_steering(
                transcripts,
                &attempt.harness,
                root,
                &working_dir,
                attempt.session_id.as_deref(),
                None,
            );
            let steering = match messages {
                Some(count) => NodeSteering::read(
                    &attempt.node_id,
                    attempt.iter,
                    &attempt.harness,
                    count as u32,
                ),
                None => NodeSteering::unreadable(
                    &attempt.node_id,
                    attempt.iter,
                    &attempt.harness,
                    reason.unwrap_or_else(|| "unreadable".to_string()),
                ),
            };
            steering.interactive(attempt.interactive)
        })
        .collect()
}
