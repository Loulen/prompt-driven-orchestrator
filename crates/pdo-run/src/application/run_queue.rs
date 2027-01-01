//! The **Runs en attente** (API 0.46): a Run whose provider answered
//! `Assignment::Wait` is created and waits (`RunStatus::WaitingForRunner`);
//! nothing of it starts. When the provider signals that a place may have
//! freed (`Host::runner_place_freed`), and at the daemon's start, the core
//! walks the waiting Runs in order of creation and asks again for each one's
//! Affectation, up to the first one that still waits. A Run that only a
//! provided Runner may take (its `off` stands under a Plancher imposé) holds
//! back nobody. A Run that leaves the queue goes to its Runner (its branch
//! pushed and cloned there for a provided one) and starts; a Run refused
//! meanwhile fails with the provider's reason.
//!
//! A refusal at the creation is not a Run: [`refused`] is the caller's error.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use pdo_extension_api::AssignmentRequest;
use pdo_runner::application::registry::Placed;
use tracing::{info, warn};

use crate::application::affectation::{record_assignment, Assigned};
use crate::application::create_run::freeze;
use crate::application::cut_creation::Starting;
use crate::application::events::{emit_run_event, load_events};
use crate::application::paths::effective_repo_root;
use crate::domain::event::EventKind;
use crate::domain::projection;
use crate::domain::run_summary::RunSummary;
use crate::domain::session_run::scope::Sessions;
use crate::domain::state::{RunState, RunStatus};
use crate::Runs;

mod refusal;

pub use crate::domain::state::never_left_queue;
pub use refusal::{
    failure_payload, failure_sentence, refusal_text, refused_sentence, GIT_CREDENTIALS_REFUSED,
    REFUSED_LEAD, RUN_REFUSED,
};
pub(crate) use refusal::{git_refused, refusal_answer, refused};

/// The first preparation `events` record (CORE-441), if the Run was prepared.
fn first_preparation(
    events: &[crate::domain::event::Event],
) -> Option<crate::domain::state::RunPreparation> {
    events
        .iter()
        .find(|e| e.kind == EventKind::RunPreparing)
        .and_then(|e| crate::domain::state::RunPreparation::of_payload(e.payload.as_ref()))
}

/// The waiting Runs among `summaries`, oldest first: the order they leave
/// the queue in.
pub fn waiting_in_order(summaries: &[RunSummary]) -> Vec<String> {
    in_order(
        summaries
            .iter()
            .map(|s| (s.run_id.as_str(), s.started_at.as_deref(), &s.status)),
    )
}

/// The rank of each waiting Run in the queue, `1` for the next to leave it.
pub fn queue_ranks(summaries: &[RunSummary]) -> HashMap<String, u32> {
    waiting_in_order(summaries).into_iter().zip(1..).collect()
}

/// The waiting Runs among `(run_id, started_at, status)`, by their start,
/// then their id.
fn in_order<'a>(
    runs: impl Iterator<Item = (&'a str, Option<&'a str>, &'a RunStatus)>,
) -> Vec<String> {
    let mut waiting: Vec<(&str, &str)> = runs
        .filter(|(_, _, status)| **status == RunStatus::WaitingForRunner)
        .map(|(id, started_at, _)| (started_at.unwrap_or(""), id))
        .collect();
    waiting.sort();
    waiting.into_iter().map(|(_, id)| id.to_string()).collect()
}

/// What became of a waiting Run asked again.
enum Departure {
    /// It left the queue: started, failed, or no longer waiting.
    Left,
    /// It still waits: so do the Runs behind it.
    StillWaits,
    /// It still waits for a provided Runner, the only ones its Plancher
    /// imposé leaves it, or for a newer one than some there: the Runs behind
    /// it may start on the embedded one, or on those too old for it.
    WaitsAside,
}

impl Runs {
    /// The rank of each waiting Run in the queue, over every Run (not only
    /// those a caller may read): `1` for the next to leave it.
    pub async fn queue_ranks(&self) -> HashMap<String, u32> {
        match self.store().summaries(Sessions::Shown).await {
            Ok(summaries) => queue_ranks(&summaries),
            Err(e) => {
                warn!("the waiting Runs could not be read: {e:#}");
                HashMap::new()
            }
        }
    }

    /// Ask again for the Affectation of the waiting Runs, oldest first, up to
    /// the first one that still waits. One walk at a time; a signal during a
    /// walk is served by the next one; put off during a Drain's pause, a
    /// second at most whatever Runner freed a place
    /// (`walk_after_the_drain_pause`).
    pub async fn walk_waiting_runs(self: &Arc<Self>) {
        if self.walk_after_the_drain_pause() {
            return;
        }
        self.walk_now().await
    }

    /// One walk of the waiting Runs, now.
    pub(crate) async fn walk_now(self: &Arc<Self>) {
        // Without a provider (uninstalled since), the waiting Runs leave for
        // the embedded Runner, as every Run without one.
        let _walk = self.queue_walk.lock().await;
        let summaries = match self.store().summaries(Sessions::Shown).await {
            Ok(summaries) => summaries,
            Err(e) => {
                warn!("the waiting Runs could not be read: {e:#}");
                return;
            }
        };
        // ADR-0133: the Reprises first, ahead of the new Runs.
        if !Box::pin(self.walk_resumes(&summaries)).await {
            return;
        }
        for run_id in waiting_in_order(&summaries) {
            if let Departure::StillWaits = self.ask_again(&run_id).await {
                return;
            }
        }
    }

    /// Ask again where the waiting Run `run_id` runs, and act on the answer.
    async fn ask_again(self: &Arc<Self>, run_id: &str) -> Departure {
        let Some(state) = self.waiting_state(run_id).await else {
            return Departure::Left;
        };
        let repo = effective_repo_root(self, &state);
        let harnesses =
            crate::application::agent_chain::run_harnesses_of(self, run_id, &state).await;
        let request = AssignmentRequest::new(run_id)
            .in_project(self.run_project(run_id))
            .by(state.created_by.clone())
            .without_repository(state.place.no_repo)
            .of_session(state.session.is_some())
            .holding_no_place(state.holds_no_place())
            .waiting(true);
        let request = harnesses.asked_in(request);
        let runners = self.runners().clone();
        let floor = self.floor_of_waiting(&state);
        let affectation = match floor.place(&runners, request, repo.clone()).await {
            Ok(Placed::On(affectation)) => affectation,
            Ok(Placed::Waits(_))
                if floor.excludes_embedded() || runners.too_old_for(run_id).is_some() =>
            {
                return Departure::WaitsAside
            }
            Ok(Placed::Waits(_)) => return Departure::StillWaits,
            Ok(Placed::Refused(refusal)) => {
                self.fail_waiting(run_id, refused_sentence(&refusal)).await;
                return Departure::Left;
            }
            Err(e) => {
                warn!("run {run_id}: {e}");
                return Departure::StillWaits;
            }
        };
        if affectation.runner.is_some() {
            if let Err(e) = self.move_to_runner(run_id, &state, repo.clone()).await {
                let (runners, run, root) = (runners.clone(), run_id.to_string(), repo.clone());
                let _ = tokio::task::spawn_blocking(move || runners.abandon_creation(&run, &root))
                    .await;
                self.fail_waiting(run_id, failure_sentence(&e)).await;
                return Departure::Left;
            }
        }
        let assigned = Assigned {
            runner: affectation.runner,
            name: affectation.name,
            waits: false,
        };
        // On the embedded Runner, an extension may impose the Sandbox.
        let raised = match floor.raises().filter(|_| assigned.is_embedded()) {
            Some(imposed) => match freeze::raised(self, imposed).await {
                Ok(sandbox) => Some(sandbox),
                Err((_, body)) => {
                    let why = body["error"].as_str().unwrap_or("no Sandbox").to_string();
                    self.fail_waiting(run_id, why).await;
                    return Departure::Left;
                }
            },
            None => None,
        };
        // Stopped meanwhile: the Runner it was given frees its place.
        let starts = self.leave_queue(run_id, &assigned, raised.as_ref()).await
            && self.start_after_wait(run_id).await;
        if !starts && assigned.runner.is_some() {
            let (run, root) = (run_id.to_string(), repo);
            let _ =
                tokio::task::spawn_blocking(move || runners.abandon_creation(&run, &root)).await;
        }
        Departure::Left
    }

    /// Where `run_id`, just created, stands: its place in the queue if it
    /// waits (read over every Run only then, so a Run that started costs one
    /// projection), its preparation if it is prepared on a Runner (CORE-441).
    pub(crate) async fn created_standing(
        &self,
        run_id: &str,
    ) -> (Option<u32>, Option<crate::domain::state::RunPreparation>) {
        let Ok(events) = load_events(self, run_id).await else {
            return (None, None);
        };
        let Some(state) = projection::project(&events) else {
            return (None, None);
        };
        match state.status {
            RunStatus::WaitingForRunner => (self.queue_ranks().await.remove(run_id), None),
            RunStatus::Preparing => (None, state.affectation.preparation),
            // Its preparation already ended (a clone refused at once): the
            // answer still says it was prepared, so a caller waiting for the
            // end reads how it ended.
            _ => (None, first_preparation(&events)),
        }
    }

    /// The projected state of `run_id`, if it still waits.
    async fn waiting_state(&self, run_id: &str) -> Option<RunState> {
        let events = load_events(self, run_id).await.ok()?;
        projection::project(&events).filter(|s| s.status == RunStatus::WaitingForRunner)
    }

    /// The waiting Run goes to the provided Runner it was just assigned to:
    /// its branch pushed, cloned there with its secondary snapshots, then
    /// provisioned there as at a creation.
    async fn move_to_runner(
        &self,
        run_id: &str,
        state: &RunState,
        repo: PathBuf,
    ) -> anyhow::Result<()> {
        self.clone_on_runner(run_id, state, repo.clone()).await?;
        self.provision_on_runner(run_id, state, repo).await
    }

    /// Record that the Run left the queue for its Runner (`RunAssigned`,
    /// `runner: null` for the embedded one, with the Sandbox it was `raised`
    /// to there): it is `Running` again. `false`, nothing recorded, when it was
    /// stopped meanwhile: it never went there. Its end is held back from the
    /// read to the write.
    pub(crate) async fn leave_queue(
        &self,
        run_id: &str,
        assigned: &Assigned,
        raised: Option<&freeze::Sandbox>,
    ) -> bool {
        let _end_held_back = self.hold_pause().await;
        if self.waiting_state(run_id).await.is_none() {
            return false;
        }
        if assigned.runner.is_some() {
            record_assignment(self, run_id, assigned, None).await;
        } else {
            let mut payload = serde_json::json!({ "runner": null, "waited": true });
            if let Some(sandbox) = raised {
                sandbox.write(&mut payload);
            }
            emit_run_event(self, run_id, EventKind::RunAssigned, Some(payload)).await;
        }
        info!(
            "run {run_id}: leaves the queue for {}",
            assigned
                .name
                .as_deref()
                .map(|name| format!("Runner `{name}`"))
                .unwrap_or_else(|| "the embedded Runner".into())
        );
        true
    }

    /// Start the Run that left the queue, as its creation would have.
    /// `false` when it is no longer `Running` (stopped meanwhile).
    pub(crate) async fn start_after_wait(self: &Arc<Self>, run_id: &str) -> bool {
        self.start_placed(run_id, None).await
    }

    /// [`Self::start_after_wait`], `starting` held until its first nodes are
    /// launched.
    pub(crate) async fn start_placed(
        self: &Arc<Self>,
        run_id: &str,
        starting: Option<Starting>,
    ) -> bool {
        let Some(state) = load_events(self, run_id)
            .await
            .ok()
            .and_then(|events| projection::project(&events))
        else {
            return false;
        };
        if state.status != RunStatus::Running {
            return false;
        }
        let worktree = crate::application::paths::run_worktree(self, &state);
        let manager_enabled = self
            .settings
            .defaults()
            .await
            .is_some_and(|d| d.manager_enabled)
            && state.session.is_none();
        crate::application::create_run::launch::launch(
            self,
            run_id,
            &worktree,
            !state.sandbox.is_off(),
            crate::application::manager::name_hint_of(&state),
            manager_enabled,
            starting,
        )
        .await;
        true
    }

    /// A waiting Run that cannot leave the queue for its Runner fails, with
    /// why. Nothing for a Run stopped meanwhile: it stays as it was stopped.
    async fn fail_waiting(&self, run_id: &str, reason: String) {
        if self.waiting_state(run_id).await.is_none() {
            return;
        }
        warn!("run {run_id}: leaves the queue failed: {reason}");
        emit_run_event(
            self,
            run_id,
            EventKind::RunFailed,
            Some(serde_json::json!({ "reason": reason })),
        )
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_waiting_runs_leave_in_order_of_creation() {
        let waiting = RunStatus::WaitingForRunner;
        let runs = [
            ("c", Some("2026-12-03T18:00:02.000Z"), &waiting),
            ("a", Some("2026-12-03T18:00:00.000Z"), &waiting),
            ("r", Some("2026-12-03T17:00:00.000Z"), &RunStatus::Running),
            ("b2", Some("2026-12-03T18:00:01.000Z"), &waiting),
            ("b1", Some("2026-12-03T18:00:01.000Z"), &waiting),
        ];
        assert_eq!(in_order(runs.into_iter()), vec!["a", "b1", "b2", "c"]);
    }

    #[test]
    fn a_run_that_never_left_the_queue_is_told_apart() {
        use crate::domain::event::Event;
        let ev = |kind| Event {
            id: None,
            run_id: "r".into(),
            ts: "t".into(),
            kind,
            node_id: None,
            iter: None,
            payload: None,
        };
        assert!(!never_left_queue(&[ev(EventKind::RunStarted)]));
        let waited = [
            ev(EventKind::RunStarted),
            ev(EventKind::RunWaitingForRunner),
        ];
        assert!(never_left_queue(&waited));
        let left = [
            ev(EventKind::RunStarted),
            ev(EventKind::RunWaitingForRunner),
            ev(EventKind::RunAssigned),
        ];
        assert!(!never_left_queue(&left));
    }
}
