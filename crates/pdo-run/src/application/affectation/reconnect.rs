//! A provided Runner presumed lost that comes back (CORE-502, ADR-0050 §2).
//!
//! Its provider declared it lost while its process, its sessions and its
//! clones lived on. When a place may have freed on the provider's Runners
//! (`Host::runner_place_freed`: a Runner that links again brings its places),
//! the core reaches again every Runner it holds as lost, and every one a live
//! Run's journal says it was lost on. At the opening of the link, the Runner
//! declares the node sessions still alive there, with their Tentative; the
//! decision side rules on each ([`declared_verdict`]): the current Tentative
//! of a node that loss interrupted runs on (same Tentative, nothing
//! relaunched, ADR-0049), the sessions of earlier Tentatives or ended nodes
//! are stopped there, only if they still run the declared Tentative. A
//! Runner that declares nothing changes nothing.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use pdo_extension_api::RunnerId;
use pdo_runner::application::registry::{Declaration, ProvidedRunner};
use pdo_runner::domain::contract::DeclaredSession;
use pdo_session::domain::pane::ReattachOutcome;
use tokio::sync::mpsc::UnboundedReceiver;
use tracing::{debug, error, info, warn};

use super::runner_lost_since_assignment;
use crate::application::events::{append_event, load_events};
use crate::application::node::reattach::enter_same_tentative;
use crate::application::paths::{effective_repo_root, run_dir};
use crate::domain::declared_session::{declared_verdict, DeclaredVerdict};
use crate::domain::event::{Event, EventKind};
use crate::domain::projection;
use crate::domain::state::RunState;
use crate::Runs;

/// Rule on every declaration the provided Runners make, until their wiring
/// closes.
pub async fn consume_declarations(runs: Arc<Runs>, mut declared: UnboundedReceiver<Declaration>) {
    while let Some(declaration) = declared.recv().await {
        runs.rule_on_declaration(declaration).await;
    }
}

/// One Run on a provided Runner, as the registry restores it there: its id,
/// the daemon's repository, its workspace on the Runner.
type Held = (String, PathBuf, PathBuf);

impl Runs {
    /// Reach again every provided Runner declared lost, and every one a live
    /// Run's journal says it was lost on, holding the Runs assigned to it: a
    /// Runner back declares what still runs there. One that cannot be reached
    /// stays lost, silently: the next signal tries again.
    pub async fn reach_lost_runners(self: &Arc<Self>) {
        if !self.runners().has_provider() {
            return;
        }
        let mut candidates: BTreeMap<String, Vec<Held>> = self
            .runners()
            .lost_runners()
            .into_iter()
            .map(|id| (id.as_str().to_string(), Vec::new()))
            .collect();
        let mut held: Vec<(String, Held)> = Vec::new();
        for (run_id, runner) in self.runners().assigned_runs() {
            let Ok(events) = load_events(self, &run_id).await else {
                continue;
            };
            let Some(state) = projection::project(&events) else {
                continue;
            };
            if !state.status.is_live()
                || state.affectation.runner.as_deref() != Some(runner.as_str())
            {
                continue;
            }
            let Some(workspace) = state.affectation.runner_workspace.clone() else {
                continue;
            };
            if runner_lost_since_assignment(&events).as_deref() == Some(runner.as_str()) {
                candidates.entry(runner.as_str().to_string()).or_default();
            }
            let repo = effective_repo_root(self, &state);
            held.push((
                runner.as_str().to_string(),
                (run_id, repo, PathBuf::from(workspace)),
            ));
        }
        for (runner, run) in held {
            if let Some(runs) = candidates.get_mut(&runner) {
                runs.push(run);
            }
        }
        for (runner, held) in candidates {
            let registry = self.runners().clone();
            let id = RunnerId::new(runner.clone());
            let reached =
                tokio::task::spawn_blocking(move || registry.reach_again(&id, &held)).await;
            match reached {
                Ok(Ok(())) => debug!("Runner `{runner}`: reached again"),
                Ok(Err(e)) => debug!("Runner `{runner}`: not reached again yet: {e:#}"),
                Err(e) => warn!("Runner `{runner}`: reaching it again panicked: {e}"),
            }
        }
    }

    /// What a provided Runner declared at the opening of its link: each Run's
    /// sessions ruled on against its journal, under the Run's turn (a
    /// relaunch never races it), stopped there or reattached.
    pub async fn rule_on_declaration(&self, declaration: Declaration) {
        let mut by_run: BTreeMap<String, Vec<DeclaredSession>> = BTreeMap::new();
        for session in declaration.sessions {
            by_run
                .entry(session.run_id.clone())
                .or_default()
                .push(session);
        }
        let runner = declaration.runner;
        let on = declaration.on;
        for (run_id, sessions) in by_run {
            let _turn = self.rebinding.turn(&run_id).await;
            // A journal that cannot be read rules on nothing: never stop a
            // session on a read error.
            let events = match load_events(self, &run_id).await {
                Ok(events) => events,
                Err(e) => {
                    warn!("run {run_id}: the sessions Runner `{runner}` declares are left: {e:#}");
                    continue;
                }
            };
            let state = projection::project(&events);
            if state.is_none() {
                warn!(
                    "Runner `{runner}` back: run {run_id} is unknown to this daemon, \
                     its {} session(s) left as they are",
                    sessions.len()
                );
            }
            let mut reattach = Vec::new();
            for session in sessions {
                match declared_verdict(&session, runner.as_str(), state.as_ref(), &events) {
                    DeclaredVerdict::Reattach => reattach.push(session),
                    DeclaredVerdict::Stop(why) => {
                        let run_dir = state.as_ref().map(|state| run_dir(self, state));
                        stop_declared(&runner, &on, session, run_dir, why).await
                    }
                    DeclaredVerdict::Keep(why) => debug!(
                        "Runner `{runner}` back: session {} left ({why})",
                        session.session
                    ),
                }
            }
            if let (Some(state), false) = (state, reattach.is_empty()) {
                self.reattach_declared(&runner, &on, &state, &events, reattach)
                    .await;
            }
        }
    }

    /// The nodes `sessions` run run on again on `runner`, back: the Run is
    /// recorded on it again (no longer lost), its placement there restored,
    /// then each node re-enters its Tentative as a reattach does, admission
    /// gate included. A session the cap leaves no room for is stopped, its
    /// node left interrupted; when none runs on again, the Run is recorded
    /// lost again, as it was.
    async fn reattach_declared(
        &self,
        runner: &RunnerId,
        on: &Arc<dyn ProvidedRunner>,
        state: &RunState,
        events: &[Event],
        sessions: Vec<DeclaredSession>,
    ) {
        let run_id = state.run_id.clone();
        let repo = effective_repo_root(self, state);
        if let Some(workspace) = &state.affectation.runner_workspace {
            on.restore(&run_id, &repo, std::path::Path::new(workspace));
        }
        if let Err(e) = append_event(self, &on_runner(state, runner, None)).await {
            error!("run {run_id}: Runner `{runner}` back, not recorded: {e:#}");
            return;
        }
        let mut entered = 0;
        for session in sessions {
            let (node, iter) = (session.node_id.clone(), session.iter);
            match enter_same_tentative(self, events, &run_id, &node, iter).await {
                Ok(()) => {
                    entered += 1;
                    info!(
                        "run {run_id}: {node} iter {iter} runs on again on Runner `{runner}`, \
                         back (session {}, attempt {})",
                        session.session,
                        session.attempt.unwrap_or(1)
                    );
                    self.sessions()
                        .started_named(&session.session, state.created_by.clone());
                }
                Err(ReattachOutcome::CapReached { live, cap }) => {
                    info!(
                        "run {run_id}: {node} iter {iter} not reattached: {live} live sessions \
                         of {cap}, it stays interrupted"
                    );
                    let run_dir = Some(run_dir(self, state));
                    stop_declared(runner, on, session, run_dir, "the session cap is reached").await;
                }
                Err(refused) => {
                    warn!("run {run_id}: {node} iter {iter} not reattached: {refused:?}")
                }
            }
        }
        if entered == 0 {
            let lost = on_runner(
                state,
                runner,
                Some("the Runner came back, but none of its nodes ran on again"),
            );
            if let Err(e) = append_event(self, &lost).await {
                error!("run {run_id}: the loss of its Runner not recorded again: {e:#}");
            }
        }
    }
}

/// The Run `state` on `runner` again: back (`lost` none), or lost again.
fn on_runner(state: &RunState, runner: &RunnerId, lost: Option<&str>) -> Event {
    let mut payload = serde_json::json!({
        "runner": runner.as_str(),
        "runner_name": state.affectation.runner_name,
        "workspace_root": state.affectation.runner_workspace,
        "prepared_in_ms": state.affectation.runner_prepared_in_ms,
        "reference": state.affectation.runner_reference,
    });
    match lost {
        Some(detail) => payload["lost"] = serde_json::json!(detail),
        None => payload["back"] = serde_json::json!(true),
    }
    Event {
        id: None,
        run_id: state.run_id.clone(),
        ts: pdo_kernel::clock::now_iso(),
        kind: EventKind::RunAssigned,
        node_id: None,
        iter: None,
        payload: Some(payload),
    }
}

/// Stop a session `runner` declared, there, only if it still runs the
/// declared Tentative: one launched since under its name is never touched.
/// Its pane is frozen first in `run_dir` (the Run's, when the daemon knows
/// it), so its terminal stays readable: the launch of the next iteration
/// freezes it too, but finds it gone when this stop came first.
async fn stop_declared(
    runner: &RunnerId,
    on: &Arc<dyn ProvidedRunner>,
    session: DeclaredSession,
    run_dir: Option<PathBuf>,
    why: &str,
) {
    let name = session.session.clone();
    let on = on.clone();
    let stop = move || {
        if let Some(run_dir) = run_dir {
            on.freeze_pane(&run_dir, &session.run_id, &session.node_id, session.iter);
        }
        on.stop_declared(&session)
    };
    match tokio::task::spawn_blocking(stop).await {
        Ok(true) => info!("Runner `{runner}` back: session {name} stopped ({why})"),
        Ok(false) => debug!(
            "Runner `{runner}` back: session {name} not stopped ({why}): gone, or another \
             Tentative runs under its name"
        ),
        Err(e) => warn!("session {name}: not stopped: {e}"),
    }
}
