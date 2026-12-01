//! The run context behind [`ReviewRuns`]: its log, its projection, its
//! repository and worktree, its Pipeline Manager started on demand and the
//! manager's tmux session.

use std::sync::Arc;

use pdo_kernel::Actor;
use pdo_run::application::events::{append_event, load_events};
use pdo_run::application::manager::ensure_run_manager;
use pdo_run::application::paths::effective_repo_root;
use pdo_run::application::refs::{reviewed_secondaries, run_worktree_dir};
use pdo_run::domain::event::Event;
use pdo_run::domain::projection::project;
use pdo_run::domain::state::RunState;
use pdo_run::Runs;

use crate::application::ports::{BoxFuture, ReviewRuns, ReviewedRun, SecondaryRepo};

/// The Runs of the run context, as the review reads and writes them.
pub struct ContextRuns(pub Arc<Runs>);

impl ReviewRuns for ContextRuns {
    fn load<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Result<Option<ReviewedRun>, String>> {
        Box::pin(async move {
            let events = load_events(&self.0, run_id)
                .await
                .map_err(|e| e.to_string())?;
            // CORE-383: a Run sans dépôt has nothing to review (no branch, no
            // diff): to the Review it is no Run.
            Ok(project(&events)
                .filter(|state| !state.place.no_repo)
                .map(|state| ReviewedRun {
                    repo: effective_repo_root(&self.0, &state),
                    worktree: run_worktree_dir(&self.0, &state),
                    secondaries: reviewed_secondaries(&self.0, &state)
                        .into_iter()
                        .map(|s| SecondaryRepo {
                            pin: s.pin,
                            repo: s.repo,
                            snapshot: s.snapshot,
                        })
                        .collect(),
                    events,
                    state,
                }))
        })
    }

    fn append<'a>(&'a self, event: &'a Event) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            append_event(&self.0, event)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn projects_of_run<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Vec<String>> {
        Box::pin(self.0.projects_of_run(run_id))
    }

    fn ensure_manager<'a>(
        &'a self,
        run_id: &'a str,
        run: &'a RunState,
        actor: &'a Actor,
        first_message: &'a str,
    ) -> BoxFuture<'a, Result<bool, (u16, serde_json::Value)>> {
        Box::pin(async move {
            ensure_run_manager(&self.0, run_id, run, actor, Some(first_message))
                .await
                .map_err(|(status, body)| (status.as_u16(), body))
        })
    }

    fn manager_screen(&self, run_id: &str) -> Option<String> {
        let session = pdo_session::domain::names::manager_session_name(run_id);
        let runner = self.0.runner();
        // A capture that fails once is not a session gone: ask again.
        runner
            .capture(&session)
            .or_else(|| runner.session_alive(&session).then(String::new))
    }

    fn paste_to_manager(&self, run_id: &str, message: &str) {
        let session = pdo_session::domain::names::manager_session_name(run_id);
        self.0.runner().paste_message(&session, message);
    }
}
