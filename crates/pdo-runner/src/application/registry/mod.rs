//! The Runners of a daemon (CORE-388): the embedded one, always there, and
//! those an extension provides, each Run on exactly one of them.
//!
//! [`RunnerRegistry`] asks the provider for the **Affectation** of a Run,
//! remembers it, and routes every operation of the [`Runner`] port to the
//! Runner of the Run it is about: a Commande de nœud by its Tentative, a
//! session by its name, a workspace by its path. The decision side keeps one
//! port, one link and one ledger; which Runner answers is the registry's
//! business. A Run assigned nowhere (no provider, an old journal) is on the
//! embedded Runner.

mod capacity;
mod disk;
mod drain;
mod end_of_run;
mod placed;
mod ports;
mod provided;
mod queue;
mod reach;
mod resume_point;
mod routing;
mod routing_workspaces;
mod sessions;

pub use drain::{DrainLifted, DRAIN_WALK_PAUSE};
pub use placed::{runner_name, Affectation, Placed};
pub use ports::{PortConnection, PortRefused};
pub use provided::{
    refused_by_runner, Declaration, ProvidedRunner, RunnerConnector, RunnerRefusedRun,
};
pub use reach::HeldRun;
pub use sessions::run_of_session;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use pdo_extension_api::{Assignment, AssignmentRequest, RunnerId, RunnerProvider};
use pdo_session::application::ports::Tmux;
use tracing::warn;

use super::{BoxFuture, Runner};
use crate::domain::contract::Sequenced;
use crate::domain::placement::run_of_path;

/// The daemon's Runners and the Affectation of every Run.
pub struct RunnerRegistry {
    embedded: Arc<dyn Runner>,
    provider: Option<Arc<dyn RunnerProvider>>,
    connector: Option<Arc<dyn RunnerConnector>>,
    provided: Mutex<HashMap<RunnerId, Arc<dyn ProvidedRunner>>>,
    assignments: Mutex<HashMap<String, RunnerId>>,
    /// The Runners that drain (ADR-0133): no Run is placed there, until
    /// the Drain ends (asked by the provider) or, on the Runner's stop
    /// signal, until a new Instance of it links or it is lost.
    draining: Mutex<HashMap<RunnerId, drain::Draining>>,
    /// A walk of the waiting Runs waits for the end of a Drain's pause.
    walk_put_off: std::sync::atomic::AtomicBool,
    /// What a lifted Drain calls: the daemon asks the waiting Runs again.
    drain_lifted: Mutex<Option<DrainLifted>>,
    /// The Runners being reached again ([`Self::reach_again`]): one attempt
    /// at a time each.
    reaching: Mutex<std::collections::HashSet<RunnerId>>,
    /// The Runs ended on a provided Runner, told it (ADR-0136).
    entrusting: end_of_run::Entrusting,
}

impl RunnerRegistry {
    /// The embedded Runner alone: every Run runs in the daemon.
    pub fn embedded_only(embedded: Arc<dyn Runner>) -> Arc<Self> {
        Self::new(embedded, None, None)
    }

    /// The embedded Runner, and the Runners `provider` provides, reached
    /// through `connector`.
    pub fn new(
        embedded: Arc<dyn Runner>,
        provider: Option<Arc<dyn RunnerProvider>>,
        connector: Option<Arc<dyn RunnerConnector>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            embedded,
            provider,
            connector,
            provided: Mutex::default(),
            assignments: Mutex::default(),
            draining: Mutex::default(),
            walk_put_off: Default::default(),
            drain_lifted: Mutex::default(),
            reaching: Mutex::default(),
            entrusting: Default::default(),
        })
    }

    /// Whether an extension provides Runners.
    pub fn has_provider(&self) -> bool {
        self.provider.is_some() && self.connector.is_some()
    }

    /// The embedded Runner.
    pub fn embedded(&self) -> &Arc<dyn Runner> {
        &self.embedded
    }

    /// Ask the provider where the Run of `request` runs, and remember it.
    /// A sandboxed Run, a Run of a repository a provided Runner cannot host,
    /// a provider that panics: the embedded Runner, with a warning. A Run
    /// that waits or is refused is remembered nowhere.
    pub fn assign(&self, request: &AssignmentRequest, repo: &Path) -> Placed {
        let (Some(provider), Some(_)) = (&self.provider, &self.connector) else {
            return Placed::embedded();
        };
        let answer =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| provider.assign(request)))
                .unwrap_or_else(|_| {
                    warn!(
                        "the Runner provider panicked assigning run {}: embedded Runner",
                        request.run_id
                    );
                    Assignment::Embedded
                });
        // A Runner the provider named but the core does not keep: the
        // provider is told at once, as for an Affectation forgotten later.
        let overruled = |id: &RunnerId| self.tell_forgotten(&request.run_id, id);
        let runner = match answer {
            Assignment::Embedded => None,
            Assignment::Wait | Assignment::Refused(_) if request.sandboxed => {
                warn!(
                    "run {}: a sandboxed Run stays on the embedded Runner, whatever the \
                     provider answers",
                    request.run_id
                );
                None
            }
            Assignment::Wait => {
                self.record(&request.run_id, None);
                return Placed::Waits(None);
            }
            Assignment::Refused(refusal) => {
                self.record(&request.run_id, None);
                return Placed::Refused(refusal);
            }
            Assignment::Runner(id) if request.sandboxed => {
                warn!(
                    "run {}: a sandboxed Run stays on the embedded Runner, whatever the \
                     provider answers",
                    request.run_id
                );
                overruled(&id);
                None
            }
            Assignment::Runner(id) if self.still_draining(&id) => {
                self.overrule_for_drain(&request.run_id, &id);
                let name = self.name_of(&id);
                overruled(&id);
                self.record(&request.run_id, None);
                return Placed::Waits(Some(format!(
                    "the Runner {name} it was given to drains: it waits for another one"
                )));
            }
            Assignment::Runner(id) => {
                let provided = self.fresh(&id);
                match provided.as_ref().map(|p| p.can_host(repo)) {
                    Some(Ok(())) => {
                        if let Some(p) = &provided {
                            p.adopt(&request.run_id, request.actor.clone());
                        }
                        Some(id)
                    }
                    Some(Err(why)) => {
                        warn!(
                            "run {}: Runner `{id}` cannot host it ({why}): embedded Runner",
                            request.run_id
                        );
                        overruled(&id);
                        None
                    }
                    None => {
                        overruled(&id);
                        None
                    }
                }
            }
        };
        self.record(&request.run_id, runner.clone());
        let name = runner.as_ref().map(|id| self.name_of(id));
        Placed::On(Affectation { runner, name })
    }

    /// How people read `runner`: the name its provider gives it, its id
    /// without a provider.
    pub fn name_of(&self, runner: &RunnerId) -> String {
        match &self.provider {
            Some(provider) => runner_name(provider.as_ref(), runner),
            None => runner.to_string(),
        }
    }

    /// Remember where a Run runs (`None`: embedded), as its journal says.
    pub fn record(&self, run_id: &str, runner: Option<RunnerId>) {
        let _held = self.entrusting.hold();
        let mut assignments = self.assignments();
        match runner {
            Some(id) => {
                assignments.insert(run_id.to_string(), id);
            }
            None => {
                assignments.remove(run_id);
            }
        }
    }

    /// Forget the Affectation of `run_id`: its creation, or its relaunch on
    /// a new Runner, failed after it. A Run that was on a provided Runner
    /// leaves it, and its provider is told ([`RunnerProvider::forget`]) so
    /// it frees what it reserved; a panic of the provider is a warning.
    /// Nothing for a Run on the embedded Runner.
    pub fn forget(&self, run_id: &str) {
        let Some(runner) = self.assignments().remove(run_id) else {
            return;
        };
        if let Some(provided) = self.provided_map().get(&runner).cloned() {
            provided.drop_affectation(run_id);
        }
        self.tell_forgotten(run_id, &runner);
    }

    /// The creation of `run_id` (from the daemon's repository `repo`)
    /// failed after its Affectation: the branch pushed for its provided
    /// Runner is deleted from the remote, then the Affectation forgotten
    /// ([`Self::forget`]). Nothing for a Run on the embedded Runner.
    pub fn abandon_creation(&self, run_id: &str, repo: &Path) {
        if let Some(provided) = self.provided_for(run_id) {
            provided.unpush_run(run_id, repo);
        }
        self.forget(run_id);
    }

    /// Tell the provider the Affectation of `run_id` to `runner` is
    /// forgotten; a panic of the provider is a warning.
    fn tell_forgotten(&self, run_id: &str, runner: &RunnerId) {
        if let Some(provider) = &self.provider {
            let told =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| provider.forget(run_id)));
            if told.is_err() {
                warn!("the Runner provider panicked forgetting run {run_id} on `{runner}`");
            }
        }
    }

    /// Remember a Run already cloned on a provided Runner (a daemon restart).
    pub fn restore(
        &self,
        run_id: &str,
        runner: &RunnerId,
        daemon_root: &Path,
        workspace_root: &Path,
        actor: Option<pdo_extension_api::Actor>,
    ) {
        if let Some(provided) = self.provided(runner) {
            provided.restore(run_id, daemon_root, workspace_root, actor);
        }
        self.record(run_id, Some(runner.clone()));
    }

    /// The provided Runner a Run is on, `None` for the embedded one.
    pub fn runner_of(&self, run_id: &str) -> Option<RunnerId> {
        self.assignments().get(run_id).cloned()
    }

    /// The Runs assigned to `runner`.
    pub fn runs_on(&self, runner: &RunnerId) -> Vec<String> {
        let mut runs: Vec<String> = self
            .assignments()
            .iter()
            .filter(|(_, id)| *id == runner)
            .map(|(run, _)| run.clone())
            .collect();
        runs.sort();
        runs
    }

    /// The provider declared `runner` lost: it takes no more commands (they
    /// fail at once, naming the loss), and a later Affectation to the same
    /// name reaches it afresh.
    pub fn mark_lost(&self, runner: &RunnerId, detail: &str) {
        self.draining_map().remove(runner);
        if let Some(lost) = self.provided(runner) {
            lost.mark_lost(detail);
        }
    }

    /// Reset the mirror of a Run on a provided Runner to the last commit
    /// that Runner pushed; `None` for a Run on the embedded Runner.
    pub fn reset_mirror(&self, run_id: &str, daemon_root: &Path) -> anyhow::Result<Option<String>> {
        match self.provided_for(run_id) {
            Some(provided) => provided.reset_mirror(run_id, daemon_root),
            None => Ok(None),
        }
    }

    /// Whether `runner` was declared lost since this daemon reached it.
    pub fn is_lost(&self, runner: &RunnerId) -> bool {
        self.provided_map().get(runner).is_some_and(|p| p.is_lost())
    }

    /// The provided Runner a Run is on.
    pub fn provided_for(&self, run_id: &str) -> Option<Arc<dyn ProvidedRunner>> {
        let id = self.runner_of(run_id)?;
        self.provided(&id)
    }

    /// Apply a completion a provided Runner relayed; `None` when the Run is
    /// on no provided Runner.
    pub fn apply_completion<'a>(&'a self, event: &'a Sequenced) -> BoxFuture<'a, Option<u16>> {
        Box::pin(async move {
            let run = event.event.key()?.run_id.clone();
            let provided = self.provided_for(&run)?;
            provided.apply_completion(event).await
        })
    }

    /// Answer a completion already applied to an agent still waiting.
    pub fn answer_duplicate(&self, event: &Sequenced) {
        if let Some(provided) = event.event.key().and_then(|k| self.provided_for(&k.run_id)) {
            provided.answer_duplicate(event);
        }
    }

    /// The tmux of a session's Runner, `None` when it runs on the daemon's.
    pub fn tmux_of_session(&self, session: &str) -> Option<Arc<dyn Tmux>> {
        let run = run_of_session(session)?;
        Some(self.provided_for(&run)?.tmux())
    }

    /// The provided Runner named `id`, reached afresh if it was lost.
    pub fn fresh(&self, id: &RunnerId) -> Option<Arc<dyn ProvidedRunner>> {
        let connector = self.connector.as_ref()?;
        let mut provided = self.provided_map();
        if provided.get(id).is_some_and(|p| p.is_lost()) {
            provided.remove(id);
        }
        Some(
            provided
                .entry(id.clone())
                .or_insert_with(|| connector.connect(id))
                .clone(),
        )
    }

    fn provided(&self, id: &RunnerId) -> Option<Arc<dyn ProvidedRunner>> {
        let connector = self.connector.as_ref()?;
        let mut provided = self.provided_map();
        Some(
            provided
                .entry(id.clone())
                .or_insert_with(|| connector.connect(id))
                .clone(),
        )
    }

    /// The Runner of a Run: its provided one, or the embedded one.
    fn of_run(&self, run_id: &str) -> Arc<dyn Runner> {
        match self.provided_for(run_id) {
            Some(provided) => provided,
            None => self.embedded.clone(),
        }
    }

    /// The Runner of a path of a Run (`…/.pdo/runs/<id>/…`).
    fn of_path(&self, path: &Path) -> Arc<dyn Runner> {
        match run_of_path(path) {
            Some(run) => self.of_run(&run),
            None => self.embedded.clone(),
        }
    }

    /// The Runner of a session, by the Run its name carries.
    fn of_session(&self, session: &str) -> Arc<dyn Runner> {
        match run_of_session(session) {
            Some(run) => self.of_run(&run),
            None => self.embedded.clone(),
        }
    }

    fn every_provided(&self) -> Vec<Arc<dyn ProvidedRunner>> {
        self.provided_map().values().cloned().collect()
    }

    fn assignments(&self) -> std::sync::MutexGuard<'_, HashMap<String, RunnerId>> {
        self.assignments.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn provided_map(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<RunnerId, Arc<dyn ProvidedRunner>>> {
        self.provided.lock().unwrap_or_else(|e| e.into_inner())
    }
}
