//! The **Run en préparation** (CORE-441): a Run its Affectation puts on a
//! provided Runner is answered as soon as it is made on the daemon; its
//! Runner gets its workspace afterwards, on a detached task.
//!
//! The Run is `Preparing` from its `RunPreparing` (its Runner, its phase):
//! its branch is pushed, cloned there with its secondary repositories
//! (`cloning`; without a repository, its folder is made there), then
//! provisioned there (`provisioning`). Nothing of it starts meanwhile. Then
//! its `RunAssigned` makes it `Running` and its first nodes start, as a
//! waiting Run's do when it leaves the queue; or it fails, its `RunFailed`
//! saying the cause of the clone (a refused one named as CORE-444 names it),
//! and the provider frees its place. A Run stopped while it was prepared ends
//! `Halted`, and the Runner frees what it took.
//!
//! A daemon that restarts with Runs en préparation resumes each one on its
//! Runner ([`Runs::resume_preparing_runs`]); one that can no longer be
//! prepared fails with why. None is left `Preparing`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use pdo_extension_api::RunnerId;
use tracing::{info, warn};

use crate::application::affectation::{owner_of, record_assignment, Assigned};
use crate::application::events::{emit_run_event, load_events};
use crate::application::paths::effective_repo_root;
use crate::application::run_queue::{failure_payload, failure_sentence};
use crate::domain::event::EventKind;
use crate::domain::projection;
use crate::domain::session_run::scope::Sessions;
use crate::domain::state::{PreparationPhase, RunState, RunStatus};
use crate::Runs;

/// The reason of a Run en préparation that cannot resume after a restart of
/// the daemon because no extension provides Runners any more.
pub const NO_PROVIDER_ANY_MORE: &str =
    "the daemon restarted while the Run was being prepared on its Runner, and no \
     extension provides Runners any more: start it again";

impl Runs {
    /// The Run `run_id`, just made on the daemon, is prepared on `runner`
    /// (`name` to people), `no_repo` without a repository: its
    /// `RunPreparing`, then the preparation on a detached task. Returns at
    /// once.
    pub(crate) async fn begin_preparation(
        self: &Arc<Self>,
        run_id: &str,
        runner: RunnerId,
        name: String,
        no_repo: bool,
    ) {
        self.preparing(run_id, (&runner, &name), PreparationPhase::Cloning, no_repo)
            .await;
        info!("Run {run_id} is prepared on Runner `{name}`");
        let (runs, run) = (self.clone(), run_id.to_string());
        tokio::spawn(async move { runs.prepare(&run, runner, name).await });
    }

    /// The Run `run_id`, rooted at `root`, will not be prepared on `runner`,
    /// which its Affectation gave it: that Runner frees its place. Nothing
    /// without one.
    pub(crate) async fn never_prepared(&self, run_id: &str, runner: Option<RunnerId>, root: &Path) {
        let Some(runner) = runner else {
            return;
        };
        self.runners().record(run_id, Some(runner));
        crate::application::affectation::forget_assignment(self, run_id, root).await;
    }

    /// Record the phase the preparation of `run_id` on `runner` reached.
    async fn preparing(
        &self,
        run_id: &str,
        (runner, name): (&RunnerId, &str),
        phase: PreparationPhase,
        no_repo: bool,
    ) {
        let mut payload = serde_json::json!({
            "runner": runner.as_str(),
            "runner_name": name,
            "phase": phase.word(),
        });
        if no_repo {
            payload["no_repo"] = true.into();
        }
        emit_run_event(self, run_id, EventKind::RunPreparing, Some(payload)).await;
    }

    /// Prepare `run_id` on `runner`: cloned, provisioned, then started; or
    /// failed with the cause. A Run that stopped meanwhile frees the Runner.
    async fn prepare(self: &Arc<Self>, run_id: &str, runner: RunnerId, name: String) {
        let Some(state) = self.preparing_state(run_id).await else {
            // Stopped before its preparation began: nothing was taken there
            // but the place.
            self.runners().record(run_id, Some(runner.clone()));
            self.abandon_preparation(run_id, None).await;
            return;
        };
        let repo = effective_repo_root(self, &state);
        self.runners().record(run_id, Some(runner.clone()));
        if let Err(e) = self.clone_on_runner(run_id, &state, repo.clone()).await {
            self.preparation_failed(run_id, &state, &e).await;
            return;
        }
        if Self::provisions(&state) {
            if self.preparing_state(run_id).await.is_some() {
                let no_repo = state.place.no_repo;
                let phase = PreparationPhase::Provisioning;
                self.preparing(run_id, (&runner, &name), phase, no_repo)
                    .await;
            }
            if let Err(e) = self.provision_on_runner(run_id, &state, repo).await {
                self.preparation_failed(run_id, &state, &e).await;
                return;
            }
        }
        // Its end is held back from this read to the write of its Affectation.
        let end_held_back = self.hold_pause().await;
        if self.preparing_state(run_id).await.is_none() {
            drop(end_held_back);
            info!("run {run_id}: stopped while it was prepared, its Runner frees it");
            self.abandon_preparation(run_id, Some(&state)).await;
            return;
        }
        let assigned = Assigned {
            runner: Some(runner),
            name: Some(name.clone()),
            waits: false,
        };
        record_assignment(self, run_id, &assigned, None).await;
        drop(end_held_back);
        info!("run {run_id}: prepared on Runner `{name}`, its first nodes start");
        if !self.start_after_wait(run_id).await {
            self.abandon_preparation(run_id, Some(&state)).await;
        }
    }

    /// The preparation of `run_id` failed with `error`: the Runner frees what
    /// it took, and the Run fails with the cause, if it is still prepared.
    async fn preparation_failed(&self, run_id: &str, state: &RunState, error: &anyhow::Error) {
        let reason = failure_sentence(error);
        warn!("run {run_id}: its preparation failed: {reason}");
        let Some(now) = self.run_state(run_id).await else {
            return;
        };
        // Prepared meanwhile by another preparation (a daemon that restarted
        // and resumed it): that one holds the Runner's place.
        if now.affectation.runner_workspace.is_some() {
            return;
        }
        self.abandon_preparation(run_id, Some(state)).await;
        if now.status != RunStatus::Preparing {
            return;
        }
        emit_run_event(
            self,
            run_id,
            EventKind::RunFailed,
            Some(failure_payload(error)),
        )
        .await;
    }

    /// The branch pushed for the Runner deleted from the remote, the
    /// Affectation forgotten and its provider told.
    async fn abandon_preparation(&self, run_id: &str, state: Option<&RunState>) {
        let repo = match state {
            Some(state) => effective_repo_root(self, state),
            None => match self.run_state(run_id).await {
                Some(state) => effective_repo_root(self, &state),
                None => self.repo_root.clone(),
            },
        };
        crate::application::affectation::forget_assignment(self, run_id, &repo).await;
    }

    /// The projected state of `run_id`, if it is still prepared.
    async fn preparing_state(&self, run_id: &str) -> Option<RunState> {
        self.run_state(run_id)
            .await
            .filter(|state| state.status == RunStatus::Preparing)
    }

    async fn run_state(&self, run_id: &str) -> Option<RunState> {
        let events = load_events(self, run_id).await.ok()?;
        projection::project(&events)
    }

    /// At the daemon's start: every Run en préparation resumes on its Runner
    /// (on a detached task each), or fails with why it cannot. None is left
    /// `Preparing`.
    pub async fn resume_preparing_runs(self: &Arc<Self>) {
        let summaries = match self.store().summaries(Sessions::Shown).await {
            Ok(summaries) => summaries,
            Err(e) => {
                warn!("the Runs en préparation could not be read: {e:#}");
                return;
            }
        };
        for summary in summaries
            .iter()
            .filter(|s| s.status == RunStatus::Preparing)
        {
            let run_id = summary.run_id.clone();
            let Some(state) = self.preparing_state(&run_id).await else {
                continue;
            };
            let Some(preparation) = state.affectation.preparation.clone() else {
                continue;
            };
            if !self.runners().has_provider() {
                warn!("run {run_id}: {NO_PROVIDER_ANY_MORE}");
                emit_run_event(
                    self,
                    &run_id,
                    EventKind::RunFailed,
                    Some(serde_json::json!({ "reason": NO_PROVIDER_ANY_MORE })),
                )
                .await;
                continue;
            }
            let runner = RunnerId::new(preparation.runner.clone());
            self.runners()
                .resume_preparation(&run_id, &runner, owner_of(&state));
            info!(
                "run {run_id}: its preparation on Runner `{}` resumes",
                preparation.runner_name
            );
            let runs = self.clone();
            tokio::spawn(
                async move { runs.prepare(&run_id, runner, preparation.runner_name).await },
            );
        }
    }
}

/// The work on the provided Runner, shared with a waiting Run that leaves the
/// queue for one (`run_queue`).
impl Runs {
    /// The Run's branch pushed, then cloned on the provided Runner it is
    /// assigned to, with its secondary snapshots. A remote that refuses the
    /// credentials is named in the error (`GitRefusal`, CORE-444).
    pub(crate) async fn clone_on_runner(
        &self,
        run_id: &str,
        state: &RunState,
        repo: PathBuf,
    ) -> anyhow::Result<()> {
        let secondaries: Vec<(PathBuf, PathBuf, String)> = state
            .target_repos
            .iter()
            .map(|pin| {
                (
                    PathBuf::from(&pin.repo),
                    pdo_workspace::domain::worktree_layout::secondary_snapshot_path(
                        &repo, run_id, &pin.alias,
                    ),
                    pin.sha.clone(),
                )
            })
            .collect();
        let (runners, run) = (self.runners().clone(), run_id.to_string());
        tokio::task::spawn_blocking(move || runners.take_waiting(&run, &repo, &secondaries)).await?
    }

    /// Whether the Run has provisioning rules to apply on its Runner.
    pub(crate) fn provisions(state: &RunState) -> bool {
        state
            .provisioning_rules
            .iter()
            .any(|scoped| !scoped.rules.is_empty())
    }

    /// The Run's provisioning rules applied in its clone on the provided
    /// Runner, as at a creation on the daemon.
    pub(crate) async fn provision_on_runner(
        &self,
        run_id: &str,
        state: &RunState,
        repo: PathBuf,
    ) -> anyhow::Result<()> {
        let rules = state.provisioning_rules.clone();
        let git_ref = state.fork_sha.clone().unwrap_or_else(|| "HEAD".to_string());
        let (runners, run) = (self.runners().clone(), run_id.to_string());
        tokio::task::spawn_blocking(move || {
            use pdo_runner::application::workspaces::Workspaces;
            if rules.iter().any(|scoped| !scoped.rules.is_empty()) {
                let plan = runners.resolve_provisioning(&repo, &rules, &git_ref)?;
                let worktree =
                    pdo_workspace::domain::worktree_layout::worktree_dir_for_run(&repo, &run);
                runners.provision_missing(&repo, &worktree, &plan)?;
            }
            anyhow::Ok(())
        })
        .await?
    }
}
