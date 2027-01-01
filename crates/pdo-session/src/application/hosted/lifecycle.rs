//! How a Session hébergée ends (on « terminate », or when its process exits)
//! and how a daemon takes back those a previous one held.

use std::sync::Arc;
use std::time::Duration;

use pdo_extension_api::{
    EndReason, HostedRefusal, HostedSession, HostedState, SessionKind, SessionRef,
};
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
        if !record.is_live() {
            return Ok(record.session);
        }
        if let Some(run) = &record.run {
            self.runs.terminate(&run.run_id, actor).await?;
            info!("Terminated hosted session {}", record.id());
            return self.standing(record.id());
        }
        // Ended in between (its process exited): it keeps its reason.
        let (ended, changed) = self
            .registry
            .update(record.id(), |r| {
                r.end_by(
                    EndReason::Terminated,
                    Some(actor),
                    &pdo_kernel::clock::now_iso(),
                )
            })
            .unwrap_or((record, false));
        if changed {
            self.tmux.kill(ended.id());
            info!("Terminated hosted session {}", ended.id());
            self.runs.place_freed();
        }
        Ok(ended.session)
    }

    /// At boot, before the router serves: a live record whose session is
    /// still in tmux is taken back with who started it (`running`, or still
    /// `awaiting_user`); one whose session is gone ended while no daemon
    /// watched (`exited`). The live sessions of an extension this daemon does
    /// not have are terminated (`terminated`), their record kept: nothing runs
    /// without the extension that governs it. The Runs de session answer for
    /// themselves ([`HostedRuns`](super::HostedRuns)). Blocking: it asks tmux.
    pub fn restore(&self) {
        let installed = self.host.installed();
        for record in self.registry.all() {
            if !record.is_live() || record.run.is_some() {
                continue;
            }
            let now = pdo_kernel::clock::now_iso();
            if !installed.contains(&record.session.extension) {
                warn!(
                    "hosted session {} of the absent extension `{}` is terminated",
                    record.id(),
                    record.session.extension
                );
                self.registry
                    .update(record.id(), |r| r.end(EndReason::Terminated, &now));
                self.tmux.kill(record.id());
                continue;
            }
            if self.tmux.session_exists(record.id()) {
                self.registry.update(record.id(), |r| r.run(&now));
                self.ledger
                    .adopt(session_ref(&record), record.session.started_by.clone());
            } else {
                warn!(
                    "hosted session {} was gone when the daemon started",
                    record.id()
                );
                self.registry
                    .update(record.id(), |r| r.end(EndReason::Exited, &now));
            }
        }
    }

    /// Publish the Artefacts live that changed, then end (`exited`) every
    /// running session whose tmux session is gone: its process exited. A
    /// session still `starting` is being launched or waits, and one set aside
    /// holds no process: both are left alone.
    /// The Runs of the sessions it saw gone: theirs to end. Blocking: it asks
    /// tmux and reads the disk.
    pub fn reconcile(&self) -> Vec<String> {
        self.scan_live();
        let (mut freed, mut gone) = (false, Vec::new());
        for record in self.registry.all() {
            let running = matches!(
                record.session.state,
                HostedState::Running | HostedState::AwaitingUser
            );
            if !running || record.is_set_aside() || self.tmux.session_exists(record.id()) {
                continue;
            }
            if let Some(run) = &record.run {
                gone.push(run.run_id.clone());
                continue;
            }
            let now = pdo_kernel::clock::now_iso();
            // Terminated in between: its reason stands.
            let exited = self
                .registry
                .update(record.id(), |r| r.end(EndReason::Exited, &now));
            if let Some((_, true)) = exited {
                info!("Hosted session {} exited", record.id());
                freed = true;
            }
        }
        if freed {
            self.runs.place_freed();
        }
        gone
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

/// The session `record` is, as the extensions see it.
fn session_ref(record: &HostedRecord) -> SessionRef {
    SessionRef::new(record.id(), SessionKind::Hosted)
        .hosted_by(&record.session.extension, &record.session.key)
}
