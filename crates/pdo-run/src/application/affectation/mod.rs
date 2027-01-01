//! Where a Run runs (CORE-388): its **Affectation** to the embedded Runner or
//! to a Runner an extension provides, recorded in its journal
//! (`RunAssigned`), restored at boot, and asked again when the Runner it was
//! on is lost.
//!
//! A Run stays on its Runner from its creation to its end — every NodeRun and
//! its Pipeline Manager. A provided Runner its provider declares lost
//! interrupts every live node of the Runs on it (`runner_lost`); relaunching
//! one of them asks for a new Affectation, resets the mirror to the last
//! commit that Runner pushed, and starts the node again from there. Nothing
//! is relaunched by itself (ADR-0049). A Runner presumed lost that comes back
//! declares the sessions still alive there: the node its loss interrupted
//! runs on again, and the sessions of earlier Tentatives are stopped
//! ([`reconnect`], CORE-502).

use std::path::Path;
use std::sync::Arc;

use pdo_extension_api::RunnerId;
use pdo_runner::application::relay::RunOwner;
use tracing::{error, info, warn};

use crate::application::events::{append_event, archived_run_ids, load_events};
use crate::application::paths::effective_repo_root;
use crate::domain::event::{Event, EventKind};
use crate::domain::projection;
use crate::domain::projection::interrupt_payload;
use crate::domain::runner_loss::lost_reason;
use crate::domain::session_run::scope::Sessions;
use crate::domain::state::{LapAtWork, RunState};
use crate::Runs;

mod declared_stop;
mod floor;
mod new_run;
mod rebinding;
mod reconnect;
mod relaunch;

pub(crate) use floor::UnderFloor;
pub(crate) use new_run::{assign_new_run, would_assign_new_run, Assigned, NewRun};
pub(crate) use rebinding::Rebinding;
pub use reconnect::consume_declarations;
pub use relaunch::Moved;

pub use crate::domain::runner_loss::{
    iteration_lost_its_runner, runner_lost_by, runner_lost_since_assignment, RUNNER_LOST,
};

/// For whom the git operations of the Run `state` are made on a provided
/// Runner, as its journal says.
pub(crate) fn owner_of(state: &RunState) -> RunOwner {
    RunOwner {
        actor: state.created_by.clone(),
        project: state.project_id.clone(),
    }
}

/// Record a provided Runner's Affectation in the Run's journal, once its
/// workspace is cloned there. A Run on the embedded Runner records nothing:
/// its journal reads as before.
pub(crate) async fn record_assignment(
    runs: &Runs,
    run_id: &str,
    assigned: &Assigned,
    relaunch_of: Option<&RunnerId>,
) {
    if assigned.runner.is_none() && relaunch_of.is_none() {
        return;
    }
    let provenance = serde_json::json!({ "relaunch_of": relaunch_of.map(RunnerId::as_str) });
    Box::pin(record_assignment_with(runs, run_id, assigned, provenance)).await;
}

/// Record a provided Runner's Affectation with where it comes from
/// (`provenance`: `relaunch_of`, or `resumed_from` for the Reprise of a Run
/// set aside, ADR-0133) merged into its `RunAssigned`.
pub(crate) async fn record_assignment_with(
    runs: &Runs,
    run_id: &str,
    assigned: &Assigned,
    provenance: serde_json::Value,
) {
    let workspace_root = runs
        .runners()
        .workspace_root(run_id)
        .map(|p| p.to_string_lossy().to_string());
    // How the clone went there (its duration, its Dépôt de référence): the
    // journal says it, not only the daemon's log.
    let prepared = runs.runners().prepared(run_id).unwrap_or_default();
    let mut payload = serde_json::json!({
        "runner": assigned.runner.as_ref().map(RunnerId::as_str),
        "runner_name": assigned.name,
        "workspace_root": workspace_root,
        "prepared_in_ms": prepared.took_ms,
        "reference": prepared.reference,
    });
    if let (Some(payload), serde_json::Value::Object(extra)) = (payload.as_object_mut(), provenance)
    {
        payload.extend(extra);
    }
    let event = Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: EventKind::RunAssigned,
        node_id: None,
        iter: None,
        payload: Some(payload),
    };
    if let Err(e) = append_event(runs, &event).await {
        error!("run {run_id}: its Affectation could not be recorded: {e:#}");
    }
}

/// The Run creation (from its root `repo`: its repository, or its run dir
/// without one) failed after its
/// Affectation: the branch pushed for its Runner is deleted from the remote,
/// the Affectation forgotten, and the provider that assigned it told
/// ([`RunnerProvider::forget`](pdo_extension_api::RunnerProvider::forget)).
pub(crate) async fn forget_assignment(runs: &Runs, run_id: &str, repo: &Path) {
    if !runs.runners().has_provider() {
        return;
    }
    let (runners, run, repo) = (
        runs.runners().clone(),
        run_id.to_string(),
        repo.to_path_buf(),
    );
    if let Err(e) = tokio::task::spawn_blocking(move || runners.abandon_creation(&run, &repo)).await
    {
        warn!("run {run_id}: its Affectation was not forgotten: {e}");
    }
}

impl Runs {
    /// Read back where every live Run runs, from the last `RunAssigned` of
    /// its journal (boot). A journal without one is on the embedded Runner.
    pub async fn load_assignments(&self) -> anyhow::Result<()> {
        if !self.runners().has_provider() {
            return Ok(());
        }
        self.restore_assignments().await?;
        // ADR-0136: from now on a provided Runner is told the Runs it is
        // entrusted, each live or ended. Not when the Runs could not be
        // listed: a list missing some would remove their workspaces.
        self.runners().assignments_loaded();
        Ok(())
    }

    async fn restore_assignments(&self) -> anyhow::Result<()> {
        let archived = archived_run_ids(self).await;
        for run_id in self.store.run_ids(Sessions::Shown).await? {
            if archived.contains(&run_id) {
                continue;
            }
            // A journal that cannot be read: its Run is said live to every
            // Runner, never tidied on a read error (ADR-0136).
            let events = load_events(self, &run_id).await.unwrap_or_default();
            let Some(state) = projection::project(&events) else {
                self.runners().mark_unread(&run_id);
                continue;
            };
            if state.status == crate::domain::state::RunStatus::Archived {
                continue;
            }
            // Set aside (ADR-0133), or ended so: its workspace stays on the
            // Runner it left.
            let aside = state.affectation.set_aside.as_ref();
            let left = aside
                .and_then(|a| a.runner.as_deref())
                .or_else(|| crate::domain::departure::ended_set_aside_from(&events));
            if let Some(left) = left {
                self.runners().set_aside_from(&run_id, &RunnerId::new(left));
                if state.status.is_terminal() {
                    self.runners().mark_ended(&run_id);
                }
            }
            let (Some(runner), Some(workspace)) = (
                &state.affectation.runner,
                &state.affectation.runner_workspace,
            ) else {
                continue;
            };
            let repo = effective_repo_root(self, &state);
            self.runners().restore(
                &run_id,
                &RunnerId::new(runner.clone()),
                &repo,
                Path::new(workspace),
                owner_of(&state),
            );
            if state.status.is_terminal() {
                self.runners().mark_ended(&run_id);
            }
            info!("run {run_id}: on Runner `{runner}` (cloned under {workspace})");
        }
        Ok(())
    }

    /// Before a node of `run_id` (or its Pipeline Manager) is launched: a Run
    /// on a provided Runner that was lost moves elsewhere first
    /// ([`Self::relaunch_elsewhere`]). A Run on the embedded Runner costs
    /// nothing.
    pub async fn move_off_a_lost_runner(&self, run_id: &str) {
        if self.runners().runner_of(run_id).is_none() {
            return;
        }
        if let Err(reason) = self.relaunch_elsewhere(run_id).await {
            warn!("run {run_id}: its Runner was lost and it could not move: {reason}");
        }
    }

    /// A provider declared `runner` lost (`Host::runner_lost`): every lap at
    /// work of every Run on it is interrupted, reason `runner_lost`, and the
    /// Runner takes no more commands. Runs on other Runners are untouched.
    /// Then the waiting Runs are asked again.
    pub async fn runner_lost(self: &Arc<Self>, runner: &RunnerId, detail: &str) {
        let run_ids = self.runners().runs_on(runner);
        self.runners().mark_lost(runner, detail);
        let name = self.runners().name_of(runner);
        let mut runs = Vec::with_capacity(run_ids.len());
        for run_id in run_ids {
            let Ok(events) = load_events(self, &run_id).await else {
                continue;
            };
            if let Some(state) = projection::project(&events) {
                runs.push((run_id, state));
            }
        }
        // A Run that ended keeps its Affectation (its next relaunch moves it),
        // but nothing of it was running there.
        warn!(
            "Runner `{name}` declared lost ({detail}): {} Run(s) on it",
            active_runs(runs.iter().map(|(_, state)| &state.status))
        );
        for (run_id, state) in runs {
            // CORE-441: a Run en préparation has nothing there yet; its
            // preparation fails by itself, saying the link went down.
            if state.status == crate::domain::state::RunStatus::Preparing {
                continue;
            }
            for LapAtWork { node_id, iter, .. } in state.laps_at_work() {
                let event = Event {
                    id: None,
                    run_id: run_id.clone(),
                    ts: pdo_kernel::clock::now_iso(),
                    kind: EventKind::NodeInterrupted,
                    node_id: Some(node_id.clone()),
                    iter: Some(iter),
                    payload: Some(interrupt_payload(RUNNER_LOST, lost_reason(&name, detail))),
                };
                // Through the guard: a node that settled meanwhile is a no-op.
                if let Err(e) = append_event(self, &event).await {
                    error!("run {run_id}: {node_id} iter {iter} not interrupted: {e:#}");
                }
            }
            // The loss, in the Run's journal even without a live node: its next
            // launch, or a relaunch after a restart, moves it elsewhere.
            let lost = Event {
                id: None,
                run_id: run_id.clone(),
                ts: pdo_kernel::clock::now_iso(),
                kind: EventKind::RunAssigned,
                node_id: None,
                iter: None,
                payload: Some(serde_json::json!({
                    "runner": runner.as_str(),
                    "runner_name": name,
                    "workspace_root": state.affectation.runner_workspace,
                    "prepared_in_ms": state.affectation.runner_prepared_in_ms,
                    "reference": state.affectation.runner_reference,
                    "lost": detail,
                })),
            };
            if let Err(e) = append_event(self, &lost).await {
                error!("run {run_id}: the loss of its Runner not recorded: {e:#}");
            }
        }
        // A Run refused that Runner while it drained waits for another one:
        // asked again now that its provider knows it lost, without waiting
        // for a place to free.
        let walker = self.clone();
        tokio::spawn(async move { walker.walk_waiting_runs().await });
    }
}

/// How many of `runs` are still active (live): neither ended nor archived.
fn active_runs<'a>(runs: impl Iterator<Item = &'a crate::domain::state::RunStatus>) -> usize {
    runs.filter(|status| status.is_live()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_runner_counts_only_the_runs_still_active_on_it() {
        use crate::domain::state::RunStatus;
        let runs = [
            RunStatus::Completed,
            RunStatus::Running,
            RunStatus::Failed,
            RunStatus::AwaitingUser,
            RunStatus::Archived,
        ];
        assert_eq!(active_runs(runs.iter()), 2);
    }
}
