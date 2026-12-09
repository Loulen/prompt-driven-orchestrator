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
//! is relaunched by itself (ADR-0049).

use std::path::Path;
use std::sync::Arc;

use pdo_extension_api::{AssignmentRefusal, AssignmentRequest, RunnerId};
use pdo_pipeline::domain::pipeline::PipelineDef;
use pdo_runner::application::registry::Placed;
use tracing::{error, info, warn};

use crate::application::create_run::CreateRunRequest;
use crate::application::events::{append_event, load_events};
use crate::application::paths::effective_repo_root;
use crate::domain::admission::node_holds_session;
use crate::domain::event::{Event, EventKind};
use crate::domain::projection;
use crate::domain::projection::interrupt_payload;
use crate::Runs;

mod relaunch;

pub use relaunch::Moved;

/// The machine reason of a node interrupted because its Runner was lost.
pub const RUNNER_LOST: &str = "runner_lost";

/// What the creation of a Run decided about its Runner.
#[derive(Default)]
pub(crate) struct Assigned {
    pub runner: Option<RunnerId>,
    /// How its provider names that Runner to people.
    pub name: Option<String>,
    /// No Runner has a place for it yet (API 0.46): it is created, and waits.
    pub waits: bool,
}

/// Ask the provider (if any) where the new Run `run_id` runs, as `req` asks
/// for it in `project`, running `pipeline`. Before any of its workspace
/// exists: the registry routes its creation there. `Err`: the provider
/// refuses the Run (API 0.46), which is not created.
pub(crate) async fn assign_new_run(
    runs: &Runs,
    run_id: &str,
    repo: &Path,
    project: Option<&str>,
    req: &CreateRunRequest,
    pipeline: &PipelineDef,
    sandboxed: bool,
) -> Result<Assigned, AssignmentRefusal> {
    if !runs.runners().has_provider() {
        return Ok(Assigned::default());
    }
    // CORE-432: the harness its Agent resolves to, the Défaut being its
    // author's (the Trigger's last editor for a fired Run); CORE-444: and
    // every harness its nodes resolve to.
    let harnesses = crate::application::agent_chain::run_harnesses(
        runs,
        project,
        req.trigger_editor.as_ref().or(req.created_by.as_ref()),
        req.agent_choice.as_ref(),
        req.harness.as_deref(),
        Some(pipeline),
    )
    .await;
    let request = AssignmentRequest::new(run_id)
        .in_project(project.map(String::from))
        .by(req.created_by.clone())
        .sandboxed(sandboxed);
    let request = harnesses.asked_in(request);
    match runs.runners().assign(&request, repo) {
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

/// The Run creation (from the repository `repo`) failed after its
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
        for run_id in self.store.run_ids().await? {
            let Ok(events) = load_events(self, &run_id).await else {
                continue;
            };
            let Some(state) = projection::project(&events) else {
                continue;
            };
            if state.status == crate::domain::state::RunStatus::Archived {
                continue;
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
            );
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
        if let Err(reason) = self.relaunch_elsewhere(run_id, None).await {
            warn!("run {run_id}: its Runner was lost and it could not move: {reason}");
        }
    }

    /// A provider declared `runner` lost (`Host::runner_lost`): every live
    /// node of every Run on it is interrupted, reason `runner_lost`, and the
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
            let live: Vec<(String, i64)> = state
                .nodes
                .iter()
                .filter(|(_, ns)| node_holds_session(&ns.status))
                .map(|(id, ns)| (id.clone(), ns.iter))
                .collect();
            for (node_id, iter) in live {
                let event = Event {
                    id: None,
                    run_id: run_id.clone(),
                    ts: pdo_kernel::clock::now_iso(),
                    kind: EventKind::NodeInterrupted,
                    node_id: Some(node_id.clone()),
                    iter: Some(iter),
                    payload: Some(interrupt_payload(
                        RUNNER_LOST,
                        format!(
                            "{RUNNER_LOST}: the Runner {name} was declared lost by its \
                             provider ({detail}); relaunch the node to resume it on another \
                             Runner from its last turn end"
                        ),
                    )),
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

/// The Runner a Run was on when it was declared lost (or one of its nodes
/// interrupted as lost), if no Affectation came after: what a relaunch moves
/// the Run away from.
pub fn runner_lost_since_assignment(events: &[Event]) -> Option<String> {
    let mut runner: Option<String> = None;
    let mut lost = false;
    for event in events {
        match event.kind {
            EventKind::RunAssigned => {
                let payload = event.payload.as_ref();
                runner = payload
                    .and_then(|p| p.get("runner"))
                    .and_then(|v| v.as_str())
                    .map(String::from);
                // `lost`: the Runner it names was declared lost.
                lost = payload.is_some_and(|p| p.get("lost").is_some_and(|l| !l.is_null()));
            }
            EventKind::NodeInterrupted => {
                let code = event
                    .payload
                    .as_ref()
                    .and_then(|p| p.get("reason_code"))
                    .and_then(|v| v.as_str());
                if code == Some(RUNNER_LOST) {
                    lost = true;
                }
            }
            _ => {}
        }
    }
    if lost {
        runner
    } else {
        None
    }
}

/// Whether the iteration `(node, iter)` was last interrupted because its
/// Runner was lost: its conversation stayed there, no re-attach.
pub fn iteration_lost_its_runner(events: &[Event], node_id: &str, iter: i64) -> bool {
    events
        .iter()
        .rev()
        .find(|e| {
            e.kind == EventKind::NodeInterrupted
                && e.node_id.as_deref() == Some(node_id)
                && e.iter.unwrap_or(1) == iter
        })
        .and_then(|e| e.payload.as_ref())
        .and_then(|p| p.get("reason_code"))
        .and_then(|v| v.as_str())
        == Some(RUNNER_LOST)
}

/// The Runner the iteration `(node, iter)` was on when it was interrupted by
/// that Runner's loss: the one the last Affectation before it named.
pub fn runner_lost_by(events: &[Event], node_id: &str, iter: i64) -> Option<String> {
    let lost_at = events.iter().rposition(|e| {
        e.kind == EventKind::NodeInterrupted
            && e.node_id.as_deref() == Some(node_id)
            && e.iter.unwrap_or(1) == iter
    })?;
    events[..lost_at]
        .iter()
        .rev()
        .find(|e| e.kind == EventKind::RunAssigned)?
        .payload
        .as_ref()?
        .get("runner")?
        .as_str()
        .map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(kind: EventKind, payload: serde_json::Value) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "t".into(),
            kind,
            node_id: Some("n".into()),
            iter: Some(1),
            payload: Some(payload),
        }
    }

    #[test]
    fn a_runner_lost_after_its_affectation_is_what_a_relaunch_moves_away_from() {
        let assigned = ev(
            EventKind::RunAssigned,
            serde_json::json!({ "runner": "r1" }),
        );
        let lost = ev(
            EventKind::NodeInterrupted,
            interrupt_payload(RUNNER_LOST, "runner_lost: gone"),
        );
        assert_eq!(
            runner_lost_since_assignment(&[assigned.clone(), lost.clone()]).as_deref(),
            Some("r1")
        );
        let moved = ev(
            EventKind::RunAssigned,
            serde_json::json!({ "runner": null, "relaunch_of": "r1" }),
        );
        assert_eq!(
            runner_lost_since_assignment(&[assigned, lost.clone(), moved]),
            None
        );
        assert!(iteration_lost_its_runner(&[lost], "n", 1));
    }

    #[test]
    fn the_runner_an_iteration_lost_is_the_one_assigned_before_its_interruption() {
        let on = |runner: &str| {
            ev(
                EventKind::RunAssigned,
                serde_json::json!({ "runner": runner }),
            )
        };
        let lost = ev(
            EventKind::NodeInterrupted,
            interrupt_payload(RUNNER_LOST, "runner_lost: gone"),
        );
        let events = [on("r1"), lost, on("r2")];
        assert_eq!(runner_lost_by(&events, "n", 1).as_deref(), Some("r1"));
        assert_eq!(runner_lost_by(&events, "other", 1), None);
    }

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

    #[test]
    fn an_ordinary_interruption_moves_nothing() {
        let assigned = ev(
            EventKind::RunAssigned,
            serde_json::json!({ "runner": "r1" }),
        );
        let died = ev(
            EventKind::NodeInterrupted,
            interrupt_payload("session_died", "session_died: gone"),
        );
        assert_eq!(
            runner_lost_since_assignment(&[assigned, died.clone()]),
            None
        );
        assert!(!iteration_lost_its_runner(&[died], "n", 1));
    }
}
