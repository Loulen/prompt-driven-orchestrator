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

use std::path::{Path, PathBuf};
use std::sync::Arc;

use pdo_extension_api::{AssignmentRefusal, AssignmentRequest, RunnerId};
use pdo_pipeline::domain::pipeline::PipelineDef;
use pdo_runner::application::registry::Placed;
use pdo_runner::application::relay::RunOwner;
use tracing::{error, info, warn};

use crate::application::create_run::CreateRunRequest;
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
mod rebinding;
mod reconnect;
mod relaunch;

pub(crate) use floor::UnderFloor;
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

/// What the creation of a Run decided about its Runner.
#[derive(Default)]
pub(crate) struct Assigned {
    pub runner: Option<RunnerId>,
    /// How its provider names that Runner to people.
    pub name: Option<String>,
    /// No Runner has a place for it yet (API 0.46): it is created, and waits.
    pub waits: bool,
}

impl Assigned {
    /// It runs on the embedded Runner, now.
    pub fn is_embedded(&self) -> bool {
        self.runner.is_none() && !self.waits
    }
}

/// The new Run whose Affectation is asked.
pub(crate) struct NewRun<'a> {
    pub run_id: &'a str,
    /// Its repository, or its run dir on a provided Runner for a Run sans
    /// dépôt.
    pub root: PathBuf,
    pub project: Option<&'a str>,
    pub req: &'a CreateRunRequest,
    pub pipeline: &'a PipelineDef,
    pub sandboxed: bool,
}

/// Ask the provider (if any) where the new Run runs, under the Plancher
/// imposé `floor`. Before any of its workspace exists: the registry routes its
/// creation there. `Err`: the provider refuses the Run (API 0.46), which is
/// not created.
pub(crate) async fn assign_new_run(
    runs: &Runs,
    new: NewRun<'_>,
    floor: &UnderFloor,
) -> Result<Assigned, AssignmentRefusal> {
    let NewRun {
        run_id, req, root, ..
    } = new;
    let mut request = AssignmentRequest::new(run_id)
        .in_project(new.project.map(String::from))
        .by(req.created_by.clone())
        .without_repository(req.no_repo)
        .of_session(req.session.is_some())
        .sandboxed(new.sandboxed);
    if runs.runners().has_provider() {
        // CORE-432: the harness its Agent resolves to, the Défaut being its
        // author's (the Trigger's last editor for a fired Run); CORE-444: and
        // every harness its nodes resolve to.
        let harnesses = crate::application::agent_chain::run_harnesses(
            runs,
            new.project,
            req.trigger_editor.as_ref().or(req.created_by.as_ref()),
            req.agent_choice.as_ref(),
            req.harness.as_deref(),
            Some(new.pipeline),
        )
        .await;
        request = harnesses.asked_in(request);
    }
    let placed = floor.place(runs.runners(), request, root).await;
    match placed.map_err(|why| AssignmentRefusal::new("not_asked", why))? {
        Placed::On(affectation) => Ok(Assigned {
            runner: affectation.runner,
            name: affectation.name,
            waits: false,
        }),
        Placed::Waits(_) => Ok(Assigned {
            waits: true,
            ..Assigned::default()
        }),
        Placed::Refused(refusal) => Err(refusal),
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
