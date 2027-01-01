//! How a Session hébergée ends: on « terminate », or when its process exits.

use std::sync::Arc;
use std::time::Duration;

use pdo_extension_api::{HostedRefusal, HostedSession, HostedState};
use pdo_kernel::Actor;
use tracing::{info, warn};

use super::Hosted;
use crate::domain::hosted::HostedRecord;

/// The action of the `session` Operation that terminates a Session hébergée.
pub const TERMINATE: &str = "terminate";

impl Hosted {
    /// Terminate the session `key` of `extension` on behalf of `actor`: the
    /// Operation `session` × `terminate` on it, in its Projet. It is ended
    /// (`terminated`) **before** its tmux session is killed, so the
    /// observation of its exit never reads it as `exited`. An ended session is
    /// answered as it is.
    pub async fn terminate(
        &self,
        extension: &str,
        actor: &Actor,
        key: &str,
    ) -> Result<HostedSession, HostedRefusal> {
        let record = self.recorded(extension, key)?;
        self.authorize(actor, TERMINATE, &record)?;
        self.terminate_record(actor, record).await
    }

    /// Terminate `record` on behalf of `actor`, once allowed: see
    /// [`Self::terminate`].
    pub(super) async fn terminate_record(
        &self,
        actor: &Actor,
        record: HostedRecord,
    ) -> Result<HostedSession, HostedRefusal> {
        let Some(run) = record.run.as_ref().filter(|_| record.is_live()) else {
            return Ok(record.session);
        };
        self.runs.terminate(&run.run_id, actor).await?;
        info!("Terminated hosted session {}", record.id());
        self.standing(record.id())
    }

    /// Publish the Artefacts live that changed, then answer the Runs of the
    /// running sessions whose tmux session is gone: their process exited, and
    /// they are theirs to end. A session still `starting` is being launched or
    /// waits, and one set aside holds no process: both are left alone.
    /// Blocking: it asks tmux and reads the disk.
    pub fn reconcile(&self) -> Vec<String> {
        self.scan_live();
        let holds_a_process = |record: &HostedRecord| {
            matches!(
                record.session.state,
                HostedState::Running | HostedState::AwaitingUser
            ) && !record.is_set_aside()
        };
        self.registry
            .all()
            .into_iter()
            .filter(|record| holds_a_process(record) && !self.tmux.session_exists(record.id()))
            .filter_map(|record| Some(record.run?.run_id))
            .collect()
    }

    /// [`Self::reconcile`] every `every`, off the async runtime's threads,
    /// for as long as the daemon runs; then the Runs of the sessions gone
    /// end, and those that wait say why again.
    pub async fn watch(self: Arc<Self>, every: Duration) {
        let mut tick = tokio::time::interval(every);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let hosted = self.clone();
            match tokio::task::spawn_blocking(move || hosted.reconcile()).await {
                Ok(gone) => {
                    for run_id in &gone {
                        self.runs.exited(run_id).await;
                    }
                }
                Err(e) => warn!("the reconciliation of the hosted sessions panicked: {e}"),
            }
            let waiting = self.waiting_runs();
            if !waiting.is_empty() {
                self.runs.refresh_waits(&waiting).await;
            }
        }
    }

    /// The Runs whose session says why it waits.
    fn waiting_runs(&self) -> Vec<String> {
        self.registry
            .all()
            .into_iter()
            .filter(|record| record.session.waiting.is_some())
            .filter_map(|record| record.run.map(|run| run.run_id))
            .collect()
    }
}
